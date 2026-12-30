//! End-to-end check of the binary and JSON contract, using only synthetic data.
use serde_json::{json, Value};
use std::path::Path;
use std::process::Command;

#[test]
fn decode_frame_emits_typed_room_events_and_omits_hidden_profiles() {
    let fixture = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../fixtures/synthetic/proto_v1/response_room_events_gzip.bin");
    let output = Command::new(env!("CARGO_BIN_EXE_douyin-live-cli"))
        .arg("decode-frame")
        .arg(fixture)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let frame: Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(frame["kind"], "response");
    assert_eq!(frame["compressed"], true);
    assert_eq!(frame["response"]["needAck"], true);
    assert_eq!(frame["messageErrors"], json!([]));
    let messages = frame["messages"].as_array().unwrap();
    let kinds: Vec<_> = messages
        .iter()
        .map(|m| m["event"]["kind"].as_str().unwrap())
        .collect();
    assert_eq!(
        kinds,
        [
            "member",
            "banner",
            "room_stats",
            "ranklist_hour_entrance",
            "room_user_seq",
            "room_rank",
            "like",
            "social",
        ]
    );
    assert!(messages
        .iter()
        .all(|m| m["event"].get("payload_len").is_none()));
    assert_eq!(messages[0]["event"]["user"]["fans_club"]["level"], 8);
    assert_eq!(messages[1]["event"]["banner_data"]["title"], "合成横幅");
    assert_eq!(messages[2]["event"]["display_value"], 42);
    assert_eq!(messages[2]["event"]["total"], 123);
    assert_eq!(
        messages[3]["event"]["vertical_infos"][0]["details"][0]["pages"][1]["content"],
        "第2页"
    );
    assert_eq!(messages[4]["event"]["total_user"], 124);
    assert_eq!(messages[5]["event"]["ranks"][0]["score_str"], "42");
    assert_eq!(messages[5]["event"]["ranks"][1]["profile_hidden"], true);
    assert!(messages[5]["event"]["ranks"][1].get("user").is_none());
    assert!(!String::from_utf8(output.stdout)
        .unwrap()
        .contains("HIDDEN_SYNTHETIC_USER"));
    assert_eq!(messages[6]["event"]["count"], 2);
    assert_eq!(messages[7]["event"]["follow_count"], 4);
}
