use douyin_live_proto::{
    decode_frame, decode_message_payload, DecodedFrame, DecoderConfig, ProtocolError, RawEvent,
};
use std::fs;
use std::path::PathBuf;

fn fixture_path(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..")
        .join("fixtures")
        .join("synthetic")
        .join("proto_v1")
        .join(name)
}

fn fixture(name: &str) -> Vec<u8> {
    fs::read(fixture_path(name)).expect("synthetic fixture must exist")
}

#[test]
fn fixed_heartbeat_and_ack_fixtures_decode() {
    assert_eq!(
        decode_frame(&fixture("heartbeat.bin"), &DecoderConfig::default()).unwrap(),
        DecodedFrame::Heartbeat
    );
    let DecodedFrame::Ack { log_id, payload } =
        decode_frame(&fixture("ack.bin"), &DecoderConfig::default()).unwrap()
    else {
        panic!("ack fixture must decode as ack");
    };
    assert_eq!(log_id, 0x0102_0304_0506_0708);
    assert_eq!(payload, b"synthetic-internal-ext-1");
}

#[test]
fn fixed_chat_response_fixture_covers_known_and_unknown_messages() {
    let DecodedFrame::Response {
        frame,
        response,
        compressed,
        ..
    } = decode_frame(
        &fixture("response_chat_gzip.bin"),
        &DecoderConfig::default(),
    )
    .unwrap()
    else {
        panic!("chat fixture must decode as response");
    };
    assert!(compressed);
    assert_eq!(frame.log_id, 0x1111_2222_3333_4444);
    assert_eq!(response.cursor, "synthetic-cursor-1");
    assert!(response.need_ack);
    assert_eq!(response.messages_list.len(), 4);

    let RawEvent::Chat {
        user,
        content,
        rtf_content,
        ..
    } = decode_message_payload(
        &response.messages_list[0].method,
        &response.messages_list[0].payload,
    )
    .unwrap()
    else {
        panic!("first message must be chat");
    };
    assert_eq!(content, "排队 合成曲目[比心]");
    assert_eq!(user.nickname, "合成测试用户");
    assert_eq!(user.fans_club.as_ref().unwrap().level, 8);
    assert_eq!(
        rtf_content.unwrap().pieces,
        vec!["排队 合成曲目".to_string()]
    );

    assert!(matches!(
        decode_message_payload(
            &response.messages_list[1].method,
            &response.messages_list[1].payload
        )
        .unwrap(),
        RawEvent::EmojiChat { emoji_id: 77, .. }
    ));
    assert!(matches!(
        decode_message_payload(
            &response.messages_list[2].method,
            &response.messages_list[2].payload
        )
        .unwrap(),
        RawEvent::FansClub { event_type: 1, .. }
    ));
    assert!(matches!(
        decode_message_payload(
            &response.messages_list[3].method,
            &response.messages_list[3].payload
        )
        .unwrap(),
        RawEvent::Unknown { payload_len: 4, .. }
    ));
}

#[test]
fn fixed_control_fixture_is_recognized_as_ended() {
    let DecodedFrame::Response { response, .. } = decode_frame(
        &fixture("response_control_ended_gzip.bin"),
        &DecoderConfig::default(),
    )
    .unwrap() else {
        panic!("control fixture must decode as response");
    };
    assert!(matches!(
        decode_message_payload(
            &response.messages_list[0].method,
            &response.messages_list[0].payload
        )
        .unwrap(),
        RawEvent::Control { status: 3 }
    ));
}

#[test]
fn fixed_invalid_gzip_fixture_is_rejected_explicitly() {
    assert!(matches!(
        decode_frame(&fixture("invalid_gzip.bin"), &DecoderConfig::default()),
        Err(ProtocolError::InvalidGzip(_))
    ));
}
