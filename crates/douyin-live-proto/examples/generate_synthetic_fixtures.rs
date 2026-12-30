use douyin_live_proto::{
    encode_ack, encode_heartbeat, ChatMessage, ControlMessage, EmojiChatMessage, FansClub,
    FansClubData, FansclubMessage, HeadersList, InRoomBannerMessage, LikeMessage, MemberMessage,
    Message, PushFrame, RanklistHourEntrance, RanklistHourEntranceDetail, RanklistHourEntranceInfo,
    RanklistHourEntranceMessage, RanklistHourEntrancePage, Response, RoomRankEntry,
    RoomRankMessage, RoomStatsMessage, RoomUserSeqMessage, SocialMessage, Text, TextPiece, User,
};
use flate2::write::GzEncoder;
use flate2::Compression;
use prost::Message as ProstMessage;
use std::fs;
use std::io::Write;
use std::path::PathBuf;

fn gzip(bytes: &[u8]) -> Vec<u8> {
    let mut encoder = GzEncoder::new(Vec::new(), Compression::default());
    encoder.write_all(bytes).expect("write synthetic gzip");
    encoder.finish().expect("finish synthetic gzip")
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

fn message(method: &str, msg_id: i64, payload: Vec<u8>) -> Message {
    Message {
        method: method.to_string(),
        payload,
        msg_id,
        ..Default::default()
    }
}

fn synthetic_user() -> User {
    User {
        id: 900_001,
        short_id: 42,
        nick_name: "合成测试用户".to_string(),
        sec_uid: "synthetic-sec-uid".to_string(),
        id_str: "900001".to_string(),
        pay_grade: None,
        fans_club: Some(FansClub {
            data: Some(FansClubData {
                club_name: "合成粉丝团".to_string(),
                level: 8,
                user_fans_club_status: 1,
                anchor_id: 800_001,
                ..Default::default()
            }),
            ..Default::default()
        }),
        ..Default::default()
    }
}

fn room_events_response() -> Response {
    let member = MemberMessage {
        user: Some(synthetic_user()),
        member_count: Some(42),
        enter_type: Some(1),
        action: Some(2),
        action_description: Some("排队 合成成员提示".into()),
        user_id: Some(900001),
        ..Default::default()
    };
    let banner = InRoomBannerMessage {
        banner_data: Some(
            r#"{"title":"合成横幅","items":[{"text":"排队 合成横幅提示"}]}"#
                .as_bytes()
                .to_vec(),
        ),
        position: Some(3),
        action_type: Some(1),
        container_url: Some("https://example.invalid/banner".into()),
        ..Default::default()
    };
    let stats = RoomStatsMessage {
        display_short: Some("42".into()),
        display_middle: Some("42人".into()),
        display_long: Some("42人在线".into()),
        display_value: Some(42),
        total: Some(123),
        is_hidden: Some(false),
        ..Default::default()
    };
    let seq = RoomUserSeqMessage {
        total: Some(41),
        total_user: Some(124),
        online_user_for_anchor: Some("41人".into()),
        ..Default::default()
    };
    let list = RanklistHourEntranceInfo {
        details: vec![RanklistHourEntranceDetail {
            title: "合成小时榜".into(),
            ranklist_type: 7,
            pages: ["第1页", "第2页"]
                .into_iter()
                .map(|content| RanklistHourEntrancePage {
                    content: content.into(),
                    background_color: "#112233".into(),
                    show_times: 3,
                    content_type: 1,
                })
                .collect(),
            ..Default::default()
        }],
    };
    let entrance = RanklistHourEntranceMessage {
        info: Some(RanklistHourEntrance {
            global_infos: vec![list.clone()],
            vertical_infos: vec![list],
            ..Default::default()
        }),
        ..Default::default()
    };
    let room_rank = RoomRankMessage {
        ranks: vec![
            RoomRankEntry {
                user: Some(synthetic_user()),
                score_str: "42".into(),
                profile_hidden: false,
            },
            RoomRankEntry {
                user: Some(User {
                    nick_name: "HIDDEN_SYNTHETIC_USER".into(),
                    ..Default::default()
                }),
                score_str: "12".into(),
                profile_hidden: true,
            },
        ],
        ..Default::default()
    };
    let like = LikeMessage {
        user: Some(synthetic_user()),
        count: Some(2),
        total: Some(70),
        ..Default::default()
    };
    let social = SocialMessage {
        user: Some(synthetic_user()),
        action: Some(1),
        follow_count: Some(4),
        ..Default::default()
    };
    Response {
        messages_list: vec![
            message("WebcastMemberMessage", 201, member.encode_to_vec()),
            message("WebcastInRoomBannerMessage", 202, banner.encode_to_vec()),
            message("WebcastRoomStatsMessage", 203, stats.encode_to_vec()),
            message(
                "WebcastRanklistHourEntranceMessage",
                204,
                entrance.encode_to_vec(),
            ),
            message("WebcastRoomUserSeqMessage", 205, seq.encode_to_vec()),
            message("WebcastRoomRankMessage", 206, room_rank.encode_to_vec()),
            message("WebcastLikeMessage", 207, like.encode_to_vec()),
            message("WebcastSocialMessage", 208, social.encode_to_vec()),
        ],
        cursor: "synthetic-room-events".into(),
        internal_ext: "synthetic-ack-room-events".into(),
        need_ack: true,
        ..Default::default()
    }
}

fn main() {
    let output_dir = std::env::args_os()
        .nth(1)
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("fixtures/synthetic/proto_v1"));
    fs::create_dir_all(&output_dir).expect("create synthetic fixture directory");

    let chat = ChatMessage {
        user: Some(synthetic_user()),
        content: "排队 合成曲目[比心]".to_string(),
        event_time: 1_798_700_004_900,
        rtf_content: Some(Text {
            default_pattern: "排队 合成曲目".to_string(),
            pieces_list: vec![TextPiece {
                r#type: 1,
                string_value: "排队 合成曲目".to_string(),
            }],
            ..Default::default()
        }),
        ..Default::default()
    };
    let emoji = EmojiChatMessage {
        user: Some(synthetic_user()),
        emoji_id: 77,
        default_content: "[比心]".to_string(),
        ..Default::default()
    };
    let fan_event = FansclubMessage {
        r#type: 1,
        content: "粉丝团合成消息".to_string(),
        user: Some(synthetic_user()),
        ..Default::default()
    };
    let chat_response = Response {
        messages_list: vec![
            message("WebcastChatMessage", 101, chat.encode_to_vec()),
            message("WebcastEmojiChatMessage", 102, emoji.encode_to_vec()),
            message("WebcastFansclubMessage", 103, fan_event.encode_to_vec()),
            message(
                "WebcastFutureSyntheticMessage",
                104,
                vec![0xde, 0xad, 0xbe, 0xef],
            ),
        ],
        cursor: "synthetic-cursor-1".to_string(),
        internal_ext: "synthetic-internal-ext-1".to_string(),
        need_ack: true,
        heartbeat_duration: 10_000,
        ..Default::default()
    };

    let control = ControlMessage {
        status: 3,
        ..Default::default()
    };
    let control_response = Response {
        messages_list: vec![message(
            "WebcastControlMessage",
            105,
            control.encode_to_vec(),
        )],
        cursor: "synthetic-cursor-2".to_string(),
        internal_ext: "synthetic-internal-ext-2".to_string(),
        need_ack: true,
        ..Default::default()
    };

    let fixtures: Vec<(&str, Vec<u8>)> = vec![
        ("heartbeat.bin", encode_heartbeat()),
        (
            "ack.bin",
            encode_ack(0x0102_0304_0506_0708, "synthetic-internal-ext-1"),
        ),
        (
            "response_chat_gzip.bin",
            response_frame(0x1111_2222_3333_4444, &chat_response),
        ),
        (
            "response_control_ended_gzip.bin",
            response_frame(0x5555_6666_7777_8888, &control_response),
        ),
        (
            "response_room_events_gzip.bin",
            response_frame(9001, &room_events_response()),
        ),
        (
            "invalid_gzip.bin",
            PushFrame {
                payload_type: "msg".to_string(),
                headers_list: vec![HeadersList {
                    key: "compress_type".to_string(),
                    value: "gzip".to_string(),
                }],
                payload: vec![0x1f, 0x8b, 0x00],
                ..Default::default()
            }
            .encode_to_vec(),
        ),
    ];

    for (name, bytes) in fixtures {
        fs::write(output_dir.join(name), bytes).expect("write synthetic fixture");
    }
    println!("{}", output_dir.display());
}
