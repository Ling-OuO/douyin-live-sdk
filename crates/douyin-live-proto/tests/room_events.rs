//! Independent hand-assembled protobuf payloads, not production traffic.
//! Deliberately avoid the encoder under test for the field-number checks.
use douyin_live_proto::{
    decode_message_payload, BannerFormat, InRoomBannerMessage, ProtocolError, RawEvent,
    MAX_BANNER_JSON_BYTES,
};
use serde_json::json;

const MEMBER: &str = "WebcastMemberMessage";
const BANNER: &str = "WebcastInRoomBannerMessage";
const STATS: &str = "WebcastRoomStatsMessage";
const RANKLIST: &str = "WebcastRanklistHourEntranceMessage";

#[test]
fn member_decodes_nested_user_and_ignores_future_fields() {
    // User { id: 7, nick_name: "Amy" }, count, flags, rank, enter, action,
    // description, user_id, pop_str, anchor display text and an unknown field 100.
    let payload = b"\x12\x07\x08\x07\x1a\x03Amy\x18\x09\x28\x00\x30\x01\x38\x03\x40\x02\
                    \x48\x05\x50\x06\x5a\x02in\x60\x07\x72\x01!\x92\x01\x03\x12\x01A\xa0\x06\x01";
    let RawEvent::Member { user, details } = decode_message_payload(MEMBER, payload).unwrap()
    else {
        panic!("expected member");
    };
    assert_eq!(user.id, "7");
    assert_eq!(user.nickname, "Amy");
    assert_eq!(details.member_count, Some(9));
    assert_eq!(details.is_set_to_admin, Some(false));
    assert_eq!(details.is_top_user, Some(true));
    assert_eq!(details.rank_score, Some(3));
    assert_eq!(details.top_user_no, Some(2));
    assert_eq!(details.enter_type, Some(5));
    assert_eq!(details.action, Some(6));
    assert_eq!(details.action_description.as_deref(), Some("in"));
    assert_eq!(details.user_id.as_deref(), Some("7"));
    assert_eq!(details.pop_str.as_deref(), Some("!"));
    assert_eq!(
        details
            .anchor_display_text
            .as_ref()
            .unwrap()
            .default_pattern,
        "A"
    );
}

#[test]
fn member_preserves_large_id_as_decimal_when_user_is_absent() {
    let payload = b"\x60\xff\xff\xff\xff\xff\xff\xff\xff\x7f";
    let value = serde_json::to_value(decode_message_payload(MEMBER, payload).unwrap()).unwrap();
    assert_eq!(value["user_id"], "9223372036854775807");
    assert_eq!(value["user"]["id"], value["user_id"]);
    assert!(value.get("action").is_none());
}

#[test]
fn banner_distinguishes_json_text_missing_and_non_utf8() {
    let RawEvent::Banner(banner) = decode_message_payload(
        BANNER,
        b"\x12\x07{\"x\":1}\x18\x02\x20\x03\x2a\x01a\x32\x01b\x38\x04\x40\x05",
    )
    .unwrap() else {
        panic!("expected banner")
    };
    assert_eq!(banner.banner_format, BannerFormat::Json);
    assert_eq!(banner.banner_data, json!({"x":1}));
    assert_eq!(banner.banner_data_len, 7);
    assert_eq!(banner.position, Some(2));
    assert_eq!(banner.action_type, Some(3));
    assert_eq!(banner.container_url.as_deref(), Some("a"));
    assert_eq!(banner.lynx_container_url.as_deref(), Some("b"));
    assert_eq!(banner.container_type, Some(4));
    assert_eq!(banner.op_type, Some(5));
    for (payload, format, data) in [
        (&b"\x12\x02ok"[..], BannerFormat::Text, json!("ok")),
        (b"\x12\x02\xff\x80", BannerFormat::Binary, json!(null)),
        (b"\x12\x04null", BannerFormat::Json, json!(null)),
        (b"", BannerFormat::Missing, json!(null)),
    ] {
        let RawEvent::Banner(banner) = decode_message_payload(BANNER, payload).unwrap() else {
            panic!("expected banner")
        };
        assert_eq!(banner.banner_format, format);
        assert_eq!(banner.banner_data, data);
    }
}

#[test]
fn oversized_banner_keeps_position_and_size_without_building_a_json_tree() {
    let message = InRoomBannerMessage {
        banner_data: Some(vec![b' '; MAX_BANNER_JSON_BYTES + 1]),
        position: Some(1),
        ..Default::default()
    };
    let banner = douyin_live_proto::Banner::from(message);
    assert_eq!(banner.banner_format, BannerFormat::Oversized);
    assert_eq!(banner.position, Some(1));
    assert_eq!(banner.banner_data_len, MAX_BANNER_JSON_BYTES + 1);
    assert!(banner.banner_data.is_null());
}

#[test]
fn stats_preserve_explicit_zero_and_do_not_borrow_other_counts() {
    let payload = b"\x12\x01S\x1a\x01M\x22\x01L\x28\x2a\x30\x04\x38\x01\x40\x00\x48\x00\x50\x03";
    let stats = serde_json::to_value(decode_message_payload(STATS, payload).unwrap()).unwrap();
    assert_eq!(
        stats,
        json!({
            "kind":"room_stats", "display_short":"S", "display_middle":"M", "display_long":"L",
            "display_value":42, "display_version":4, "incremental":true, "is_hidden":false,
            "total":0, "display_type":3,
        })
    );
    let missing =
        serde_json::to_value(decode_message_payload(STATS, b"\x28\x2a").unwrap()).unwrap();
    assert_eq!(missing, json!({"kind":"room_stats", "display_value":42}));
    let seq =
        decode_message_payload("WebcastRoomUserSeqMessage", b"\x18\x02\x38\x07\x52\x01T").unwrap();
    assert_eq!(
        serde_json::to_value(seq).unwrap(),
        json!({
            "kind":"room_user_seq", "total":2, "total_user":7, "online_user_for_anchor":"T",
        })
    );
    let RawEvent::RoomUserSeq(seq) = decode_message_payload(
        "WebcastRoomUserSeqMessage",
        b"\x12\x15\x08\x09\x12\x05\x08\x01\x1a\x01A\x18\x01\x20\x02\x28\x01\x32\x01S\x3a\x01E",
    )
    .unwrap() else {
        panic!("expected contributor list")
    };
    assert_eq!(seq.ranks_list.len(), 1);
    assert_eq!(seq.ranks_list[0].score, Some(9));
    assert_eq!(seq.ranks_list[0].rank, Some(1));
    assert_eq!(seq.ranks_list[0].user.as_ref().unwrap().nickname, "A");
    assert_eq!(seq.ranks_list[0].score_description.as_deref(), Some("S"));
}

#[test]
fn ranklist_preserves_all_four_groups_and_nested_pages() {
    let payload = b"\x12\x38\
        \x0a\x0c\x0a\x0a\x0a\x03\x0a\x01A\x10\x01\x1a\x01a\
        \x12\x0c\x0a\x0a\x0a\x03\x0a\x01B\x10\x02\x1a\x01b\
        \x1a\x0c\x0a\x0a\x0a\x03\x0a\x01C\x10\x03\x1a\x01c\
        \x22\x0c\x0a\x0a\x0a\x03\x0a\x01D\x10\x04\x1a\x01d";
    let RawEvent::RanklistHourEntrance(info) = decode_message_payload(RANKLIST, payload).unwrap()
    else {
        panic!("expected hour ranklist")
    };
    for (group, title, page, kind) in [
        (info.global_infos, "a", "A", 1),
        (info.default_global_infos, "b", "B", 2),
        (info.vertical_infos, "c", "C", 3),
        (info.default_vertical_infos, "d", "D", 4),
    ] {
        assert_eq!(group.len(), 1);
        let detail = &group[0].details[0];
        assert_eq!(detail.title, title);
        assert_eq!(detail.ranklist_type, kind);
        assert_eq!(detail.pages[0].content, page);
    }
}

#[test]
fn malformed_known_methods_are_errors_and_do_not_use_prefix_matching() {
    for method in [
        MEMBER,
        BANNER,
        STATS,
        RANKLIST,
        "WebcastRoomRankMessage",
        "WebcastRoomUserSeqMessage",
        "WebcastLikeMessage",
        "WebcastSocialMessage",
    ] {
        assert!(matches!(
            decode_message_payload(method, b"\x12\x02\xff"),
            Err(ProtocolError::MessageDecode {method: actual, ..}) if actual == method
        ));
        assert!(matches!(
            decode_message_payload(&format!("{method}V2"), b"\xff"),
            Ok(RawEvent::Unknown { payload_len: 1, .. })
        ));
    }
    // The top-level length is valid but the nested info is not a message.
    assert!(matches!(
        decode_message_payload(RANKLIST, b"\x12\x01\xff"),
        Err(ProtocolError::MessageDecode { .. })
    ));
}

#[test]
fn reference_only_methods_become_bounded_known_opaque_events() {
    let RawEvent::KnownOpaque(event) =
        decode_message_payload("WebcastRoomStreamAdaptationMessage", b"\x10\x03\x1a\x03abc")
            .unwrap()
    else {
        panic!("expected known opaque event")
    };
    assert_eq!(event.method, "WebcastRoomStreamAdaptationMessage");
    assert_eq!(event.payload_len, 7);
    assert_eq!(event.fields[0].number, 2);
    assert_eq!(event.fields[0].varint, Some(3));
    assert_eq!(event.fields[1].number, 3);
    assert_eq!(event.fields[1].text.as_deref(), Some("abc"));
    assert!(matches!(
        decode_message_payload("WebcastFutureMessage", b"\x10\x01"),
        Ok(RawEvent::Unknown { .. })
    ));
}

#[test]
fn gift_sort_sync_guides_resident_and_comment_topic_decode() {
    let gift = decode_message_payload(
        "WebcastGiftMessage",
        b"\x10\x07\x18\x05\x3a\x05\x08\x07\x1a\x01A\x7a\x09\x60\x05\x82\x01\x04Rose",
    )
    .unwrap();
    let RawEvent::Gift(gift) = gift else {
        panic!("expected gift")
    };
    assert_eq!(gift.gift_id, Some(7));
    assert_eq!(gift.fan_ticket_count.as_deref(), Some("5"));
    assert_eq!(gift.user.as_ref().unwrap().nickname, "A");
    assert_eq!(gift.gift.as_ref().unwrap().name.as_deref(), Some("Rose"));
    assert_eq!(gift.gift.as_ref().unwrap().diamond_count, Some(5));

    let RawEvent::GiftSort(sort) = decode_message_payload(
        "WebcastGiftSortMessage",
        b"\x10\x03\x22\x11anchor_exhibition",
    )
    .unwrap() else {
        panic!("expected gift sort")
    };
    assert_eq!(sort.sort_type, Some(3));
    assert_eq!(sort.scene.as_deref(), Some("anchor_exhibition"));

    let RawEvent::RoomDataSync(sync) = decode_message_payload(
        "WebcastRoomDataSyncMessage",
        b"\x12\x03rid\x1a\x03key\x22\x011\x2a\x07{\"x\":1}\x32\x03log",
    )
    .unwrap() else {
        panic!("expected room sync")
    };
    assert_eq!(sync.room_id.as_deref(), Some("rid"));
    assert_eq!(sync.sync_key.as_deref(), Some("key"));
    assert_eq!(sync.version.as_deref(), Some("1"));
    assert_eq!(sync.biz_log_id.as_deref(), Some("log"));
    assert_eq!(sync.payload.value, json!({"x": 1}));
    let RawEvent::RoomDataSync(sync) = decode_message_payload(
        "WebcastRoomDataSyncMessage",
        b"\x10\xb5\xdc\xc6\x8e\x21\x1a\x03key\x20\x07\x2a\x02{}\x32\x03log",
    )
    .unwrap() else {
        panic!("expected numeric room sync")
    };
    assert_eq!(sync.room_id.as_deref(), Some("8888888885"));
    assert_eq!(sync.version.as_deref(), Some("7"));

    let RawEvent::LowPcuGuide(guide) =
        decode_message_payload("WebcastLowPcuGuideMessage", b"\x12\x07{\"a\":1}").unwrap()
    else {
        panic!("expected guide")
    };
    assert_eq!(guide.guide_data.value, json!({"a": 1}));
    let RawEvent::LowPcuGuideChat(chat) =
        decode_message_payload("WebcastLowPcuGuideChatMessage", b"\x12\x02hi").unwrap()
    else {
        panic!("expected guide chat")
    };
    assert_eq!(chat.chat_data.value, json!("hi"));

    let RawEvent::ResidentGuest(guest) =
        decode_message_payload("WebcastResidentGuestMessage", b"\x10\x02").unwrap()
    else {
        panic!("expected resident guest")
    };
    assert_eq!(guest.resident_count, Some(2));

    let RawEvent::RoomCommentTopic(topic) = decode_message_payload(
        "WebcastRoomCommentTopicMessage",
        b"\x12\x05\"blue\x18\x03\x22\x0bcomment-one",
    )
    .unwrap() else {
        panic!("expected topic")
    };
    assert_eq!(topic.count, Some(3));
    assert_eq!(topic.topic_data.value, json!("\"blue"));
    assert_eq!(topic.comments.value, json!("comment-one"));
}
