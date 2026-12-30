//! Offline end-to-end session tests using synthetic protocol frames.
//!
//! These frames are locally constructed from the documented protobuf schema.
//! They are not captured traffic and do not validate the live platform.

use douyin_live_proto::{
    decode_frame, encode_heartbeat, ChatMessage, ControlMessage, DecodedFrame, DecoderConfig,
    FansClub as ProtoFansClub, FansClubData, FansclubMessage, HeadersList, Image, Message,
    PayGrade, PushFrame, Response, User,
};
use douyin_live_sdk::events::{EventEnvelope, EventKind, LiveStatus};
use douyin_live_sdk::reconnect::ReconnectPolicy;
use douyin_live_sdk::session::{HeartbeatMode, RunOutcome, Session, SessionConfig, SessionReport};
use douyin_live_sdk::signing::NoopSigningProvider;
use douyin_live_testkit::{
    CloseSpec, ConnectionScript, Frame, ScriptedServer, ServerScript, ServerStep,
};
use flate2::write::GzEncoder;
use flate2::Compression;
use prost::Message as ProstMessage;
use std::io::Write;
use std::sync::Arc;
use std::time::Duration;
use tokio::sync::watch;
use tokio::task::JoinHandle;

const TEST_TIMEOUT: Duration = Duration::from_secs(5);
type SessionTask = JoinHandle<Result<SessionReport, douyin_live_sdk::session::SessionError>>;
type SpawnedSession = (
    Arc<Session>,
    douyin_live_sdk::queue::EventReceiver,
    watch::Sender<bool>,
    SessionTask,
);

fn gzip(bytes: &[u8]) -> Vec<u8> {
    let mut encoder = GzEncoder::new(Vec::new(), Compression::default());
    encoder.write_all(bytes).unwrap();
    encoder.finish().unwrap()
}

fn response_frame(log_id: u64, response: &Response) -> Vec<u8> {
    PushFrame {
        log_id,
        payload_type: "msg".to_string(),
        headers_list: vec![HeadersList {
            key: "compress_type".to_string(),
            value: "gzip".to_string(),
        }],
        payload: gzip(&response.encode_to_vec()),
        ..Default::default()
    }
    .encode_to_vec()
}

fn response(messages: Vec<Message>, need_ack: bool, cursor: &str, ext: &str) -> Response {
    Response {
        messages_list: messages,
        cursor: cursor.to_string(),
        fetch_interval: 100,
        now: 1_800_000_000_000,
        internal_ext: ext.to_string(),
        fetch_type: 0,
        heartbeat_duration: 10,
        need_ack,
        ..Default::default()
    }
}

fn message(method: &str, payload: Vec<u8>, msg_id: i64) -> Message {
    Message {
        method: method.to_string(),
        payload,
        msg_id,
        ..Default::default()
    }
}

fn chat_message(msg_id: i64, content: &str) -> Message {
    let chat = ChatMessage {
        user: Some(test_user()),
        content: content.to_string(),
        event_time: 1_800_000_001,
        ..Default::default()
    };
    message("WebcastChatMessage", chat.encode_to_vec(), msg_id)
}

fn test_user() -> User {
    User {
        id: 99,
        short_id: 88,
        nick_name: "小A".to_string(),
        avatar_thumb: Some(Image {
            url_list: vec![
                "https://example.invalid/avatar.jpg".to_string(),
                "https://example.invalid/backup.jpg".to_string(),
            ],
            uri: String::new(),
        }),
        pay_grade: Some(PayGrade { level: 7 }),
        fans_club: Some(ProtoFansClub {
            data: Some(FansClubData {
                club_name: "星光团".to_string(),
                level: 9,
                user_fans_club_status: 1,
                anchor_id: 1234,
                ..Default::default()
            }),
            prefer_data: Vec::new(),
        }),
        sec_uid: "sec-99".to_string(),
        id_str: "9001".to_string(),
        ..Default::default()
    }
}

fn control_message(status: i32) -> Message {
    message(
        "WebcastControlMessage",
        ControlMessage {
            status,
            ..Default::default()
        }
        .encode_to_vec(),
        900,
    )
}

fn session_config(server: &ScriptedServer) -> SessionConfig {
    let mut config = SessionConfig::new("room-7001", "viewer-9001", Arc::new(NoopSigningProvider));
    config.ws_endpoints = vec![server.url()];
    config.heartbeat_interval = Duration::from_secs(30);
    config.idle_timeout = Duration::from_secs(30);
    config.auto_reconnect = false;
    config
}

fn spawn_session(config: SessionConfig) -> SpawnedSession {
    let (session, receiver) = Session::new(config);
    let session = Arc::new(session);
    let (stop, stop_rx) = watch::channel(false);
    let task = {
        let session = session.clone();
        tokio::spawn(async move { session.run(stop_rx).await })
    };
    (session, receiver, stop, task)
}

async fn finish_task(task: SessionTask) -> SessionReport {
    tokio::time::timeout(TEST_TIMEOUT, task)
        .await
        .expect("session task timed out")
        .expect("session task panicked")
        .expect("session returned an error")
}

fn drain_events(receiver: &mut douyin_live_sdk::queue::EventReceiver) -> Vec<EventEnvelope> {
    let mut events = Vec::new();
    while let Ok(event) = receiver.try_recv() {
        events.push(event);
    }
    events
}

async fn wait_for_ack(server: &ScriptedServer, log_id: u64) -> DecodedFrame {
    server
        .wait_until(TEST_TIMEOUT, |events| {
            events.iter().find_map(|event| {
                let douyin_live_testkit::ServerEvent::FrameReceived {
                    connection: 0,
                    frame: Frame::Binary(bytes),
                } = event
                else {
                    return None;
                };
                match decode_frame(bytes, &DecoderConfig::default()).ok()? {
                    DecodedFrame::Ack { log_id: actual, .. } if actual == log_id => {
                        Some(decode_frame(bytes, &DecoderConfig::default()).unwrap())
                    }
                    _ => None,
                }
            })
        })
        .await
        .expect("ACK was not received by the scripted server")
}

#[tokio::test]
async fn gzip_chat_and_fansclub_events_are_normalized_and_acked() {
    let chat = chat_message(101, "排队 晴天");
    let fan_join = FansclubMessage {
        r#type: 1,
        content: "加入了粉丝团".to_string(),
        user: Some(test_user()),
        ..Default::default()
    };
    let response = response(
        vec![
            chat,
            message("WebcastFansclubMessage", fan_join.encode_to_vec(), 102),
        ],
        true,
        "cursor-1",
        "internal-ext-1",
    );
    let script = ServerScript::new().connection(ConnectionScript::accept_with_steps(vec![
        ServerStep::Binary(response_frame(42, &response)),
        ServerStep::Delay(Duration::from_millis(250)),
        ServerStep::Close(CloseSpec::normal("after synthetic response")),
    ]));
    let server = ScriptedServer::start(script).await.unwrap();
    let (session, mut receiver, _stop, task) = spawn_session(session_config(&server));

    let ack = wait_for_ack(&server, 42).await;
    assert_eq!(
        ack,
        DecodedFrame::Ack {
            log_id: 42,
            payload: b"internal-ext-1".to_vec(),
        }
    );

    let report = finish_task(task).await;
    assert_eq!(report.outcome, RunOutcome::Exhausted);
    let events = drain_events(&mut receiver);
    assert!(events.iter().any(|event| matches!(
        &event.kind,
        EventKind::Chat {
            user,
            content,
            event_time_ms: Some(1_800_000_001_000),
            ..
        } if content == "排队 晴天"
            && user.id == "9001"
            && user.short_id.as_deref() == Some("88")
            && user.nickname == "小A"
            && user.avatar.as_deref() == Some("https://example.invalid/avatar.jpg")
            && user.sec_uid.as_deref() == Some("sec-99")
            && user.pay_level == 7
            && user.fans_club.as_ref().is_some_and(|club| {
                club.name == "星光团" && club.level == 9 && club.anchor_id == "1234"
            })
    )));
    assert!(events.iter().any(|event| matches!(
        &event.kind,
        EventKind::FansClub {
            user,
            event_type: 1,
            content,
        } if content == "加入了粉丝团" && user.fans_club.as_ref().unwrap().level == 9
    )));

    let metrics = session.metrics().snapshot();
    assert_eq!(metrics.frames_received, 1);
    assert_eq!(metrics.messages, 2);
    assert_eq!(metrics.chats, 1);
    assert_eq!(metrics.fans_club, 1);
    assert_eq!(metrics.acks_sent, 1);
    server.shutdown().await;
}

#[tokio::test]
async fn binary_heartbeat_uses_push_frame_encoding() {
    let script = ServerScript::new().connection(ConnectionScript::accept_with_steps(vec![
        ServerStep::Delay(Duration::from_millis(350)),
        ServerStep::Close(CloseSpec::normal("heartbeat observed")),
    ]));
    let server = ScriptedServer::start(script).await.unwrap();
    let mut config = session_config(&server);
    config.heartbeat_interval = Duration::from_millis(100);
    config.heartbeat_mode = HeartbeatMode::Binary;
    let (session, mut receiver, _stop, task) = spawn_session(config);

    let frame = server
        .wait_until(TEST_TIMEOUT, |events| {
            events.iter().find_map(|event| match event {
                douyin_live_testkit::ServerEvent::FrameReceived {
                    connection: 0,
                    frame: Frame::Binary(bytes),
                } if decode_frame(bytes, &DecoderConfig::default()).ok()
                    == Some(DecodedFrame::Heartbeat) =>
                {
                    Some(bytes.clone())
                }
                _ => None,
            })
        })
        .await
        .expect("binary heartbeat was not sent");
    assert_eq!(frame, encode_heartbeat());

    let report = finish_task(task).await;
    assert_eq!(report.outcome, RunOutcome::Exhausted);
    assert!(session.metrics().snapshot().heartbeats_sent >= 1);
    let events = drain_events(&mut receiver);
    assert!(events.iter().any(|event| matches!(
        &event.kind,
        EventKind::LiveStatus {
            status: LiveStatus::Error,
            ..
        }
    )));
    assert!(!events.iter().any(|event| matches!(
        &event.kind,
        EventKind::LiveStatus {
            status: LiveStatus::Reconnecting,
            ..
        }
    )));
    server.shutdown().await;
}

#[tokio::test]
async fn websocket_ping_heartbeat_mode_is_supported() {
    let script = ServerScript::new().connection(ConnectionScript::accept_with_steps(vec![
        ServerStep::Delay(Duration::from_millis(350)),
        ServerStep::Close(CloseSpec::normal("ping observed")),
    ]));
    let server = ScriptedServer::start(script).await.unwrap();
    let mut config = session_config(&server);
    config.heartbeat_interval = Duration::from_millis(100);
    config.heartbeat_mode = HeartbeatMode::WebSocketPing;
    let (session, _receiver, _stop, task) = spawn_session(config);

    let frame = server
        .wait_until(TEST_TIMEOUT, |events| {
            events.iter().find_map(|event| match event {
                douyin_live_testkit::ServerEvent::FrameReceived {
                    connection: 0,
                    frame: Frame::Ping(bytes),
                } => Some(bytes.clone()),
                _ => None,
            })
        })
        .await
        .expect("WebSocket ping heartbeat was not sent");
    assert_eq!(frame, encode_heartbeat());

    let report = finish_task(task).await;
    assert_eq!(report.outcome, RunOutcome::Exhausted);
    assert!(session.metrics().snapshot().heartbeats_sent >= 1);
    server.shutdown().await;
}

#[tokio::test]
async fn unexpected_disconnect_reconnects_and_continues_delivery() {
    let first = response(
        vec![chat_message(11, "first")],
        false,
        "cursor-after-first",
        "ext-after-first",
    );
    let second = response(
        vec![chat_message(12, "second"), control_message(3)],
        false,
        "cursor-after-second",
        "ext-after-second",
    );
    let script = ServerScript::new()
        .connection(ConnectionScript::accept_with_steps(vec![
            ServerStep::Binary(response_frame(51, &first)),
            ServerStep::Close(CloseSpec::new(1011, "synthetic abnormal close")),
        ]))
        .connection(ConnectionScript::accept_with_steps(vec![
            ServerStep::Binary(response_frame(52, &second)),
        ]));
    let server = ScriptedServer::start(script).await.unwrap();
    let mut config = session_config(&server);
    config.auto_reconnect = true;
    config.reconnect = ReconnectPolicy {
        base_delay: Duration::from_millis(15),
        max_delay: Duration::from_millis(25),
        max_attempts: 3,
        stable_reset_after: Duration::from_secs(60),
        jitter_ratio: 0.0,
    };
    let (session, mut receiver, _stop, task) = spawn_session(config);

    let report = finish_task(task).await;
    assert_eq!(report.outcome, RunOutcome::Ended);
    server
        .wait_for_connections(2, TEST_TIMEOUT)
        .await
        .expect("session did not reconnect");

    let events = drain_events(&mut receiver);
    let chats = events
        .iter()
        .filter_map(|event| match &event.kind {
            EventKind::Chat { content, .. } => Some(content.as_str()),
            _ => None,
        })
        .collect::<Vec<_>>();
    assert_eq!(chats, vec!["first", "second"]);
    assert!(events.iter().any(|event| matches!(
        &event.kind,
        EventKind::LiveStatus {
            status: LiveStatus::Reconnecting,
            ..
        }
    )));
    assert!(events.iter().any(|event| matches!(
        &event.kind,
        EventKind::LiveStatus {
            status: LiveStatus::Ended,
            previous: Some(LiveStatus::Live),
            ..
        }
    )));
    let metrics = session.metrics().snapshot();
    assert_eq!(metrics.reconnects, 1);
    assert_eq!(metrics.chats, 2);
    server.shutdown().await;
}

#[tokio::test]
async fn initial_handshake_rejection_reconnects_without_leaking_request_url() {
    let second = response(
        vec![
            chat_message(13, "after handshake rejection"),
            control_message(3),
        ],
        false,
        "cursor-after-retry",
        "ext-after-retry",
    );
    let script = ServerScript::new()
        .connection(ConnectionScript::reject(503, "synthetic busy"))
        .connection(ConnectionScript::accept_with_steps(vec![
            ServerStep::Binary(response_frame(53, &second)),
        ]));
    let server = ScriptedServer::start(script).await.unwrap();
    let mut config = session_config(&server);
    config.auto_reconnect = true;
    config.reconnect = ReconnectPolicy {
        base_delay: Duration::from_millis(10),
        max_delay: Duration::from_millis(20),
        max_attempts: 2,
        stable_reset_after: Duration::from_secs(60),
        jitter_ratio: 0.0,
    };
    let (session, mut receiver, _stop, task) = spawn_session(config);

    let report = finish_task(task).await;
    assert_eq!(report.outcome, RunOutcome::Ended);
    server.wait_for_connections(2, TEST_TIMEOUT).await.unwrap();
    let events = drain_events(&mut receiver);
    assert!(events.iter().any(|event| matches!(
        &event.kind,
        EventKind::Chat { content, .. } if content == "after handshake rejection"
    )));
    assert!(events.iter().any(|event| matches!(
        &event.kind,
        EventKind::LiveStatus {
            status: LiveStatus::Error,
            reason,
            ..
        } if reason == "connect failed: HTTP 503"
    )));
    assert_eq!(session.metrics().snapshot().reconnects, 1);
    server.shutdown().await;
}

#[tokio::test]
async fn stalled_websocket_handshake_hits_connect_timeout() {
    let listener = tokio::net::TcpListener::bind((std::net::Ipv4Addr::LOCALHOST, 0))
        .await
        .unwrap();
    let addr = listener.local_addr().unwrap();
    let stalled = tokio::spawn(async move {
        let (_socket, _) = listener.accept().await.unwrap();
        tokio::time::sleep(Duration::from_secs(2)).await;
    });

    let mut config = SessionConfig::new(
        "room-timeout",
        "viewer-timeout",
        Arc::new(NoopSigningProvider),
    );
    config.ws_endpoints = vec![format!("ws://{addr}/?signature=must-not-leak")];
    config.connect_timeout = Duration::from_millis(60);
    config.auto_reconnect = false;
    let (session, mut receiver, _stop, task) = spawn_session(config);

    let report = finish_task(task).await;
    assert_eq!(report.outcome, RunOutcome::Exhausted);
    let events = drain_events(&mut receiver);
    assert!(events.iter().any(|event| matches!(
        &event.kind,
        EventKind::LiveStatus {
            status: LiveStatus::Error,
            reason,
            ..
        } if reason == "connect timed out"
    )));
    assert!(!events
        .iter()
        .any(|event| format!("{event:?}").contains("must-not-leak")));
    assert_eq!(session.metrics().snapshot().reconnects, 0);
    stalled.abort();
}

#[tokio::test]
async fn duplicate_message_id_is_dropped_and_not_emitted_twice() {
    let chat = chat_message(500, "排队 晴天");
    let response = response(
        vec![chat.clone(), chat, control_message(3)],
        false,
        "cursor",
        "ext",
    );
    let script = ServerScript::new().connection(ConnectionScript::accept_with_steps(vec![
        ServerStep::Binary(response_frame(60, &response)),
    ]));
    let server = ScriptedServer::start(script).await.unwrap();
    let (session, mut receiver, _stop, task) = spawn_session(session_config(&server));

    let report = finish_task(task).await;
    assert_eq!(report.outcome, RunOutcome::Ended);
    let events = drain_events(&mut receiver);
    let chat_events = events
        .iter()
        .filter(|event| matches!(event.kind, EventKind::Chat { .. }))
        .count();
    assert_eq!(chat_events, 1);
    let metrics = session.metrics().snapshot();
    assert_eq!(metrics.messages, 3);
    assert_eq!(metrics.chats, 1);
    assert_eq!(metrics.dedup_dropped, 1);
    server.shutdown().await;
}

#[tokio::test]
async fn corrupt_and_unknown_inputs_are_observable_without_stopping_session() {
    let corrupt_gzip = PushFrame {
        payload_type: "msg".to_string(),
        headers_list: vec![HeadersList {
            key: "compress_type".to_string(),
            value: "gzip".to_string(),
        }],
        payload: vec![0x1f, 0x8b, 0x00],
        ..Default::default()
    }
    .encode_to_vec();
    let malformed = response(
        vec![message("WebcastChatMessage", vec![0xff], 21)],
        false,
        "",
        "",
    );
    let unknown = response(
        vec![message("WebcastFutureMessage", vec![1, 2, 3], 22)],
        false,
        "",
        "",
    );
    let valid = response(vec![chat_message(23, "still alive")], false, "", "");
    let ending = response(vec![control_message(3)], false, "", "");

    let script = ServerScript::new().connection(ConnectionScript::accept_with_steps(vec![
        ServerStep::Binary(corrupt_gzip),
        ServerStep::Binary(response_frame(70, &malformed)),
        ServerStep::Binary(response_frame(71, &unknown)),
        ServerStep::Binary(response_frame(72, &valid)),
        ServerStep::Binary(response_frame(73, &ending)),
    ]));
    let server = ScriptedServer::start(script).await.unwrap();
    let (session, mut receiver, _stop, task) = spawn_session(session_config(&server));

    let report = finish_task(task).await;
    assert_eq!(report.outcome, RunOutcome::Ended);
    let events = drain_events(&mut receiver);
    assert!(events.iter().any(|event| matches!(
        &event.kind,
        EventKind::ProtocolError { method, .. } if method == "WebcastChatMessage"
    )));
    assert!(events.iter().any(|event| matches!(
        &event.kind,
        EventKind::Unknown {
            method,
            payload_len: 3
        } if method == "WebcastFutureMessage"
    )));
    assert!(events.iter().any(|event| matches!(
        &event.kind,
        EventKind::Chat { content, .. } if content == "still alive"
    )));

    let metrics = session.metrics().snapshot();
    assert_eq!(metrics.frames_received, 5);
    assert_eq!(metrics.frames_rejected, 1);
    assert_eq!(metrics.malformed_messages, 1);
    assert_eq!(metrics.unknown_messages, 1);
    assert_eq!(metrics.messages, 4);
    assert_eq!(metrics.chats, 1);
    server.shutdown().await;
}

#[tokio::test]
async fn mixed_room_events_are_acked_isolated_and_never_routed_as_song_requests() {
    use douyin_live_sdk::command::NormalizedDanmaku;
    let fixture =
        include_bytes!("../../../fixtures/synthetic/proto_v1/response_room_events_gzip.bin");
    let DecodedFrame::Response { mut response, .. } =
        decode_frame(fixture, &DecoderConfig::default()).unwrap()
    else {
        panic!("synthetic room events must be a response")
    };
    let list = &mut response.messages_list;
    // All methods sharing a message ID must survive. A duplicate of the
    // original member must not. Two no-ID statistics updates must both survive.
    for msg in list.iter_mut() {
        msg.msg_id = 201;
    }
    list.push(list[0].clone());
    list.push(message("WebcastRoomStatsMessage", vec![0x28, 1], 0));
    list.push(message("WebcastRoomStatsMessage", vec![0x28, 2], 0));
    list.push(message(
        "WebcastRanklistHourEntranceMessage",
        vec![0x12, 1, 0xff],
        202,
    ));
    list.push(message(
        "WebcastRoomStreamAdaptationMessage",
        vec![0x10, 3, 0x1a, 3, b'a', b'b', b'c'],
        203,
    ));
    list.push(message("WebcastFutureMessage", vec![0xff], 201));
    list.push(chat_message(201, "排队 合成点歌"));
    list.push(control_message(3));
    let script = ServerScript::new().connection(ConnectionScript::accept_with_steps(vec![
        ServerStep::Binary(response_frame(9001, &response)),
        ServerStep::Delay(Duration::from_millis(250)),
    ]));
    let server = ScriptedServer::start(script).await.unwrap();
    let (session, mut receiver, _stop, task) = spawn_session(session_config(&server));
    assert_eq!(
        wait_for_ack(&server, 9001).await,
        DecodedFrame::Ack {
            log_id: 9001,
            payload: b"synthetic-ack-room-events".to_vec()
        }
    );
    assert_eq!(finish_task(task).await.outcome, RunOutcome::Ended);
    let events = drain_events(&mut receiver);
    let routed: Vec<_> = events
        .iter()
        .filter_map(NormalizedDanmaku::from_event)
        .collect();
    assert_eq!(routed.len(), 1);
    assert_eq!(routed[0].text, "排队 合成点歌");
    let mut kinds = Vec::new();
    for event in &events {
        let json = serde_json::to_string(event).unwrap();
        assert_eq!(
            serde_json::from_str::<EventEnvelope>(&json).unwrap(),
            *event
        );
        assert!(!json.contains("HIDDEN_SYNTHETIC_USER"));
        if !matches!(event.kind, EventKind::LiveStatus { .. }) {
            kinds.push(serde_json::to_value(&event.kind).unwrap());
        }
    }
    assert_eq!(
        kinds
            .iter()
            .map(|k| k["type"].as_str().unwrap())
            .collect::<Vec<_>>(),
        [
            "member",
            "banner",
            "room_stats",
            "ranklist_hour_entrance",
            "room_user_seq",
            "room_rank",
            "like",
            "social",
            "room_stats",
            "room_stats",
            "protocol_error",
            "known_opaque",
            "unknown",
            "chat"
        ]
    );
    assert_eq!(kinds[0]["user"]["nickname"], "合成测试用户");
    assert_eq!(kinds[0]["user"]["fansClub"]["level"], 8);
    assert_eq!(kinds[0]["member_count"], 42);
    assert_eq!(
        kinds[1]["banner_data"]["items"][0]["text"],
        "排队 合成横幅提示"
    );
    assert_eq!(kinds[2]["total"], 123);
    assert_eq!(
        kinds[3]["global_infos"][0]["details"][0]["title"],
        "合成小时榜"
    );
    assert_eq!(kinds[4]["total_user"], 124);
    assert!(kinds[5]["ranks"][1].get("user").is_none());
    assert_eq!(kinds[6]["total"], 70);
    assert_eq!(kinds[7]["action"], 1);
    assert_eq!(kinds[8]["display_value"], 1);
    assert_eq!(kinds[9]["display_value"], 2);
    assert_eq!(kinds[10]["method"], "WebcastRanklistHourEntranceMessage");
    assert_eq!(kinds[11]["method"], "WebcastRoomStreamAdaptationMessage");
    assert_eq!(kinds[11]["fields"][0]["number"], 2);
    assert_eq!(kinds[12]["method"], "WebcastFutureMessage");
    let metrics = session.metrics().snapshot();
    assert_eq!(metrics.acks_sent, 1);
    assert_eq!(metrics.members, 1);
    assert_eq!(metrics.banners, 1);
    assert_eq!(metrics.room_stats, 3);
    assert_eq!(metrics.ranklist_hour_entrances, 1);
    assert_eq!(metrics.room_user_seq, 1);
    assert_eq!(metrics.room_ranks, 1);
    assert_eq!(metrics.likes, 1);
    assert_eq!(metrics.social, 1);
    assert_eq!(metrics.chats, 1);
    assert_eq!(metrics.dedup_dropped, 1);
    assert_eq!(metrics.malformed_messages, 1);
    assert_eq!(metrics.known_opaque, 1);
    assert_eq!(metrics.unknown_messages, 1);
    assert_eq!(metrics.queue_dropped, 0);
    server.shutdown().await;
}

#[tokio::test]
async fn outbound_heartbeats_do_not_mask_a_silent_server() {
    let script = ServerScript::new().connection(ConnectionScript::accept_with_steps(vec![
        ServerStep::Delay(Duration::from_secs(2)),
        ServerStep::Close(CloseSpec::normal("should have timed out first")),
    ]));
    let server = ScriptedServer::start(script).await.unwrap();
    let mut config = session_config(&server);
    config.heartbeat_interval = Duration::from_millis(100);
    config.idle_timeout = Duration::from_millis(500);
    let (session, mut receiver, _stop, task) = spawn_session(config);
    assert_eq!(finish_task(task).await.outcome, RunOutcome::Exhausted);
    assert!(session.metrics().snapshot().heartbeats_sent > 0);
    assert!(drain_events(&mut receiver).iter().any(|event| matches!(
        &event.kind, EventKind::LiveStatus { status: LiveStatus::Error, reason, .. }
        if reason == "idle timeout"
    )));
    server.shutdown().await;
}

#[tokio::test]
async fn control_status_three_transitions_to_ended_and_terminates_once() {
    let response = response(vec![control_message(0), control_message(3)], false, "", "");
    let script = ServerScript::new().connection(ConnectionScript::accept_with_steps(vec![
        ServerStep::Binary(response_frame(80, &response)),
    ]));
    let server = ScriptedServer::start(script).await.unwrap();
    let (session, mut receiver, _stop, task) = spawn_session(session_config(&server));

    let report = finish_task(task).await;
    assert_eq!(report.outcome, RunOutcome::Ended);
    assert_eq!(session.metrics().snapshot().reconnects, 0);
    server.wait_for_connections(1, TEST_TIMEOUT).await.unwrap();
    tokio::time::sleep(Duration::from_millis(80)).await;
    assert_eq!(
        server
            .events()
            .iter()
            .filter(|event| matches!(
                event,
                douyin_live_testkit::ServerEvent::ConnectionOpened { .. }
            ))
            .count(),
        1
    );

    let statuses = drain_events(&mut receiver)
        .into_iter()
        .filter_map(|event| match event.kind {
            EventKind::LiveStatus {
                status, previous, ..
            } => Some((status, previous)),
            _ => None,
        })
        .collect::<Vec<_>>();
    assert_eq!(
        statuses,
        vec![
            (LiveStatus::Connecting, Some(LiveStatus::Connecting)),
            (LiveStatus::Live, Some(LiveStatus::Connecting)),
            (LiveStatus::Ended, Some(LiveStatus::Live)),
        ]
    );
    server.shutdown().await;
}
