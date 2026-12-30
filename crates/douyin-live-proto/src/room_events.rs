//! Room event data shared between the wire decoder and the native event stream.
//! A missing scalar is different from a transmitted zero or false.
use crate::{
    GiftMessage, GiftMessageText, GiftSortMessage, InRoomBannerMessage, RawText,
    RoomUserSeqMessageContributor,
};
use serde::{Deserialize, Serialize};
use serde_json::Value;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MemberDetails {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub member_count: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub enter_type: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub action: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub action_description: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub user_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub is_set_to_admin: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub is_top_user: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub rank_score: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub top_user_no: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pop_str: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub anchor_display_text: Option<RawText>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RoomStats {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub display_short: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub display_middle: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub display_long: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub display_value: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub display_version: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub incremental: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub is_hidden: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub total: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub display_type: Option<i64>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RoomUserSeq {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub total: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub total_user: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub online_user_for_anchor: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub ranks_list: Vec<RoomUserSeqContributor>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub seats_list: Vec<RoomUserSeqContributor>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pop_str: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub popularity: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub total_user_str: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub total_str: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub total_pv_for_anchor: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub up_right_stats_str: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub up_right_stats_str_complete: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RoomUserSeqContributor {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub score: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub user: Option<crate::RawUser>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub rank: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub delta: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub is_hidden: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub score_description: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub exactly_score: Option<String>,
}

impl From<RoomUserSeqMessageContributor> for RoomUserSeqContributor {
    fn from(value: RoomUserSeqMessageContributor) -> Self {
        Self {
            score: value.score,
            user: value.user.as_ref().map(|user| crate::raw_user(Some(user))),
            rank: value.rank,
            delta: value.delta,
            is_hidden: value.is_hidden,
            score_description: value.score_description,
            exactly_score: value.exactly_score,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Banner {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub position: Option<i32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub action_type: Option<i32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub container_url: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub lynx_container_url: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub container_type: Option<i32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub op_type: Option<i32>,
    pub banner_data_len: usize,
    pub banner_format: BannerFormat,
    pub banner_data: Value,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BannerFormat {
    Missing,
    Json,
    Text,
    Binary,
    Oversized,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PayloadFormat {
    Missing,
    Json,
    Text,
    Binary,
    Oversized,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OpaquePayload {
    pub len: usize,
    pub format: PayloadFormat,
    pub value: Value,
}

pub const MAX_OPAQUE_PAYLOAD_BYTES: usize = 64 * 1024;

pub fn summarize_opaque_payload(bytes: Option<Vec<u8>>) -> OpaquePayload {
    let len = bytes.as_ref().map_or(0, Vec::len);
    let Some(bytes) = bytes else {
        return OpaquePayload {
            len,
            format: PayloadFormat::Missing,
            value: Value::Null,
        };
    };
    if bytes.len() > MAX_OPAQUE_PAYLOAD_BYTES {
        return OpaquePayload {
            len,
            format: PayloadFormat::Oversized,
            value: Value::Null,
        };
    }
    match String::from_utf8(bytes) {
        Ok(text) => match serde_json::from_str(&text) {
            Ok(value) => OpaquePayload {
                len,
                format: PayloadFormat::Json,
                value,
            },
            Err(_) => OpaquePayload {
                len,
                format: PayloadFormat::Text,
                value: Value::String(text),
            },
        },
        Err(_) => OpaquePayload {
            len,
            format: PayloadFormat::Binary,
            value: Value::Null,
        },
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Gift {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub gift_id: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fan_ticket_count: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub group_count: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub repeat_count: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub combo_count: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub user: Option<crate::RawUser>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub to_user: Option<crate::RawUser>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub repeat_end: Option<i32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub group_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub log_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub total_count: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub display_for_self: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub gift: Option<GiftInfo>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GiftInfo {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub id: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub describe: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub diamond_count: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub r#type: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub combo: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub for_fansclub: Option<bool>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GiftSort {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub sort_type: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub scene: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RoomDataSync {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub room_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub sync_key: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub version: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub biz_log_id: Option<String>,
    pub payload: OpaquePayload,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LowPcuGuide {
    pub guide_data: OpaquePayload,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LowPcuGuideChat {
    pub chat_data: OpaquePayload,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ResidentGuest {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub resident_count: Option<u32>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RoomCommentTopic {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub count: Option<u32>,
    pub topic_data: OpaquePayload,
    pub comments: OpaquePayload,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RawFieldSummary {
    pub number: u32,
    pub wire_type: u8,
    pub len: usize,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub varint: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub text: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct KnownOpaque {
    pub method: String,
    pub payload_len: usize,
    pub fields: Vec<RawFieldSummary>,
}

fn bytes_text(bytes: Option<Vec<u8>>) -> Option<String> {
    bytes.and_then(|bytes| String::from_utf8(bytes).ok())
}

impl From<GiftMessage> for Gift {
    fn from(message: GiftMessage) -> Self {
        Self {
            gift_id: message.gift_id,
            fan_ticket_count: message.fan_ticket_count.map(|value| value.to_string()),
            group_count: message.group_count.map(|value| value.to_string()),
            repeat_count: message.repeat_count.map(|value| value.to_string()),
            combo_count: message.combo_count.map(|value| value.to_string()),
            user: message
                .user
                .as_ref()
                .map(|user| crate::raw_user(Some(user))),
            to_user: message
                .to_user
                .as_ref()
                .map(|user| crate::raw_user(Some(user))),
            repeat_end: message.repeat_end,
            group_id: message.group_id,
            log_id: message.log_id,
            total_count: message.total_count,
            display_for_self: message.display_for_self,
            gift: message.gift.map(|gift| GiftInfo {
                id: gift.id,
                name: gift.name,
                describe: gift.describe,
                diamond_count: gift.diamond_count,
                r#type: gift.r#type,
                combo: gift.combo,
                for_fansclub: gift.for_fansclub,
            }),
        }
    }
}

impl From<GiftMessageText> for Gift {
    fn from(message: GiftMessageText) -> Self {
        Self {
            gift_id: message.gift_id,
            fan_ticket_count: message.fan_ticket_count,
            group_count: message.group_count,
            repeat_count: message.repeat_count,
            combo_count: message.combo_count,
            user: message
                .user
                .as_ref()
                .map(|user| crate::raw_user(Some(user))),
            to_user: message
                .to_user
                .as_ref()
                .map(|user| crate::raw_user(Some(user))),
            repeat_end: message.repeat_end,
            group_id: message.group_id,
            log_id: message.log_id,
            total_count: message.total_count,
            display_for_self: message.display_for_self,
            gift: message.gift.map(|gift| GiftInfo {
                id: gift.id,
                name: gift.name,
                describe: gift.describe,
                diamond_count: gift.diamond_count,
                r#type: gift.r#type,
                combo: gift.combo,
                for_fansclub: gift.for_fansclub,
            }),
        }
    }
}

impl From<GiftSortMessage> for GiftSort {
    fn from(message: GiftSortMessage) -> Self {
        Self {
            sort_type: message.sort_type,
            scene: message.scene,
        }
    }
}

pub fn room_data_sync_from_parts(
    room_id: Option<Vec<u8>>,
    sync_key: Option<Vec<u8>>,
    version: Option<Vec<u8>>,
    payload: Option<Vec<u8>>,
    biz_log_id: Option<Vec<u8>>,
) -> RoomDataSync {
    RoomDataSync {
        room_id: bytes_text(room_id),
        sync_key: bytes_text(sync_key),
        version: bytes_text(version),
        biz_log_id: bytes_text(biz_log_id),
        payload: summarize_opaque_payload(payload),
    }
}

pub fn room_data_sync_from_numeric_parts(
    room_id: Option<u64>,
    sync_key: Option<String>,
    version: Option<u64>,
    payload: Option<Vec<u8>>,
    biz_log_id: Option<String>,
) -> RoomDataSync {
    RoomDataSync {
        room_id: room_id.map(|value| value.to_string()),
        sync_key,
        version: version.map(|value| value.to_string()),
        biz_log_id,
        payload: summarize_opaque_payload(payload),
    }
}

// Avoid turning an untrusted large string into a much larger JSON tree.
pub const MAX_BANNER_JSON_BYTES: usize = 64 * 1024;

impl From<InRoomBannerMessage> for Banner {
    fn from(message: InRoomBannerMessage) -> Self {
        let banner_data_len = message.banner_data.as_ref().map_or(0, Vec::len);
        let (banner_format, banner_data) = match message.banner_data {
            None => (BannerFormat::Missing, Value::Null),
            Some(bytes) if bytes.len() > MAX_BANNER_JSON_BYTES => {
                (BannerFormat::Oversized, Value::Null)
            }
            Some(bytes) => match String::from_utf8(bytes) {
                Ok(text) => match serde_json::from_str(&text) {
                    Ok(json) => (BannerFormat::Json, json),
                    Err(_) => (BannerFormat::Text, Value::String(text)),
                },
                Err(_) => (BannerFormat::Binary, Value::Null),
            },
        };
        Self {
            position: message.position,
            action_type: message.action_type,
            container_url: message.container_url,
            lynx_container_url: message.lynx_container_url,
            container_type: message.container_type,
            op_type: message.op_type,
            banner_data_len,
            banner_format,
            banner_data,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RankEntry<U> {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub user: Option<U>,
    pub score_str: String,
    pub profile_hidden: bool,
}
