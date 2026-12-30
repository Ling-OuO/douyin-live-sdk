use prost::Message as ProstMessage;

#[derive(Clone, PartialEq, ProstMessage)]
pub struct HeadersList {
    #[prost(string, tag = "1")]
    pub key: String,
    #[prost(string, tag = "2")]
    pub value: String,
}

#[derive(Clone, PartialEq, ProstMessage)]
pub struct PushFrame {
    #[prost(uint64, tag = "1")]
    pub seq_id: u64,
    #[prost(uint64, tag = "2")]
    pub log_id: u64,
    #[prost(uint64, tag = "3")]
    pub service: u64,
    #[prost(uint64, tag = "4")]
    pub method: u64,
    #[prost(message, repeated, tag = "5")]
    pub headers_list: Vec<HeadersList>,
    #[prost(string, tag = "6")]
    pub payload_encoding: String,
    #[prost(string, tag = "7")]
    pub payload_type: String,
    #[prost(bytes = "vec", tag = "8")]
    pub payload: Vec<u8>,
}

#[derive(Clone, PartialEq, ProstMessage)]
pub struct Response {
    #[prost(message, repeated, tag = "1")]
    pub messages_list: Vec<Message>,
    #[prost(string, tag = "2")]
    pub cursor: String,
    #[prost(uint64, tag = "3")]
    pub fetch_interval: u64,
    #[prost(uint64, tag = "4")]
    pub now: u64,
    #[prost(string, tag = "5")]
    pub internal_ext: String,
    #[prost(uint32, tag = "6")]
    pub fetch_type: u32,
    #[prost(map = "string, string", tag = "7")]
    pub route_params: std::collections::HashMap<String, String>,
    #[prost(uint64, tag = "8")]
    pub heartbeat_duration: u64,
    #[prost(bool, tag = "9")]
    pub need_ack: bool,
    #[prost(string, tag = "10")]
    pub push_server: String,
    #[prost(string, tag = "11")]
    pub live_cursor: String,
    #[prost(bool, tag = "12")]
    pub history_no_more: bool,
}

#[derive(Clone, PartialEq, ProstMessage)]
pub struct Message {
    #[prost(string, tag = "1")]
    pub method: String,
    #[prost(bytes = "vec", tag = "2")]
    pub payload: Vec<u8>,
    #[prost(int64, tag = "3")]
    pub msg_id: i64,
    #[prost(int32, tag = "4")]
    pub msg_type: i32,
    #[prost(int64, tag = "5")]
    pub offset: i64,
    #[prost(bool, tag = "6")]
    pub need_wrds_store: bool,
    #[prost(int64, tag = "7")]
    pub wrds_version: i64,
    #[prost(string, tag = "8")]
    pub wrds_sub_key: String,
}

#[derive(Clone, PartialEq, ProstMessage)]
pub struct Common {
    #[prost(string, tag = "1")]
    pub method: String,
    #[prost(int64, tag = "2")]
    pub msg_id: i64,
    #[prost(int64, tag = "3")]
    pub room_id: i64,
    #[prost(int64, tag = "4")]
    pub create_time: i64,
    #[prost(bool, tag = "6")]
    pub is_show_msg: bool,
    #[prost(string, tag = "7")]
    pub describe: String,
    #[prost(string, tag = "12")]
    pub log_id: String,
    #[prost(message, optional, tag = "15")]
    pub user: Option<User>,
}

#[derive(Clone, PartialEq, ProstMessage)]
pub struct Image {
    #[prost(string, repeated, tag = "1")]
    pub url_list: Vec<String>,
    #[prost(string, tag = "2")]
    pub uri: String,
}

#[derive(Clone, PartialEq, ProstMessage)]
pub struct UserBadge {
    #[prost(map = "int32, message", tag = "1")]
    pub icons: std::collections::HashMap<i32, Image>,
    #[prost(string, tag = "2")]
    pub title: String,
}

#[derive(Clone, PartialEq, ProstMessage)]
pub struct FansClubData {
    #[prost(string, tag = "1")]
    pub club_name: String,
    #[prost(int32, tag = "2")]
    pub level: i32,
    #[prost(int32, tag = "3")]
    pub user_fans_club_status: i32,
    #[prost(message, optional, tag = "4")]
    pub badge: Option<UserBadge>,
    #[prost(int64, repeated, tag = "5")]
    pub available_gift_ids: Vec<i64>,
    #[prost(int64, tag = "6")]
    pub anchor_id: i64,
}

#[derive(Clone, PartialEq, ProstMessage)]
pub struct FansClub {
    #[prost(message, optional, tag = "1")]
    pub data: Option<FansClubData>,
    #[prost(message, repeated, tag = "2")]
    pub prefer_data: Vec<FansClubPreference>,
}

#[derive(Clone, PartialEq, ProstMessage)]
pub struct FansClubPreference {
    #[prost(int32, tag = "1")]
    pub key: i32,
    #[prost(message, optional, tag = "2")]
    pub value: Option<FansClubData>,
}

#[derive(Clone, PartialEq, ProstMessage)]
pub struct PayGrade {
    #[prost(int64, tag = "6")]
    pub level: i64,
}

#[derive(Clone, PartialEq, ProstMessage)]
pub struct User {
    #[prost(uint64, tag = "1")]
    pub id: u64,
    #[prost(uint64, tag = "2")]
    pub short_id: u64,
    #[prost(string, tag = "3")]
    pub nick_name: String,
    #[prost(uint32, tag = "4")]
    pub gender: u32,
    #[prost(uint32, tag = "6")]
    pub level: u32,
    #[prost(message, optional, tag = "9")]
    pub avatar_thumb: Option<Image>,
    #[prost(message, repeated, tag = "21")]
    pub badge_image_list: Vec<Image>,
    #[prost(message, optional, tag = "23")]
    pub pay_grade: Option<PayGrade>,
    #[prost(message, optional, tag = "24")]
    pub fans_club: Option<FansClub>,
    #[prost(string, tag = "46")]
    pub sec_uid: String,
    #[prost(string, tag = "1028")]
    pub id_str: String,
}

#[derive(Clone, PartialEq, ProstMessage)]
pub struct Text {
    #[prost(string, tag = "1")]
    pub key: String,
    #[prost(string, tag = "2")]
    pub default_pattern: String,
    #[prost(message, repeated, tag = "4")]
    pub pieces_list: Vec<TextPiece>,
}

#[derive(Clone, PartialEq, ProstMessage)]
pub struct TextPiece {
    #[prost(uint32, tag = "1")]
    pub r#type: u32,
    #[prost(string, tag = "11")]
    pub string_value: String,
}

#[derive(Clone, PartialEq, ProstMessage)]
pub struct ChatMessage {
    #[prost(message, optional, tag = "1")]
    pub common: Option<Common>,
    #[prost(message, optional, tag = "2")]
    pub user: Option<User>,
    #[prost(string, tag = "3")]
    pub content: String,
    #[prost(uint64, tag = "15")]
    pub event_time: u64,
    #[prost(message, optional, tag = "22")]
    pub rtf_content: Option<Text>,
}

#[derive(Clone, PartialEq, ProstMessage)]
pub struct EmojiChatMessage {
    #[prost(message, optional, tag = "1")]
    pub common: Option<Common>,
    #[prost(message, optional, tag = "2")]
    pub user: Option<User>,
    #[prost(uint64, tag = "3")]
    pub emoji_id: u64,
    #[prost(message, optional, tag = "4")]
    pub emoji_content: Option<Text>,
    #[prost(string, tag = "5")]
    pub default_content: String,
}

#[derive(Clone, PartialEq, ProstMessage)]
pub struct FansclubMessage {
    #[prost(message, optional, tag = "1")]
    pub common_info: Option<Common>,
    #[prost(int32, tag = "2")]
    pub r#type: i32,
    #[prost(string, tag = "3")]
    pub content: String,
    #[prost(message, optional, tag = "4")]
    pub user: Option<User>,
}

#[derive(Clone, PartialEq, ProstMessage)]
pub struct ControlMessage {
    #[prost(message, optional, tag = "1")]
    pub common: Option<Common>,
    #[prost(int32, tag = "2")]
    pub status: i32,
}

#[derive(Clone, PartialEq, ProstMessage)]
pub struct RoomUserSeqMessage {
    #[prost(message, optional, tag = "1")]
    pub common: Option<Common>,
    #[prost(message, repeated, tag = "2")]
    pub ranks_list: Vec<RoomUserSeqMessageContributor>,
    #[prost(int64, optional, tag = "3")]
    pub total: Option<i64>,
    #[prost(string, optional, tag = "4")]
    pub pop_str: Option<String>,
    #[prost(message, repeated, tag = "5")]
    pub seats_list: Vec<RoomUserSeqMessageContributor>,
    #[prost(int64, optional, tag = "6")]
    pub popularity: Option<i64>,
    #[prost(int64, optional, tag = "7")]
    pub total_user: Option<i64>,
    #[prost(string, optional, tag = "10")]
    pub online_user_for_anchor: Option<String>,
    #[prost(string, optional, tag = "8")]
    pub total_user_str: Option<String>,
    #[prost(string, optional, tag = "9")]
    pub total_str: Option<String>,
    #[prost(string, optional, tag = "11")]
    pub total_pv_for_anchor: Option<String>,
    #[prost(string, optional, tag = "12")]
    pub up_right_stats_str: Option<String>,
    #[prost(string, optional, tag = "13")]
    pub up_right_stats_str_complete: Option<String>,
}

#[derive(Clone, PartialEq, ProstMessage)]
pub struct RoomUserSeqMessageContributor {
    #[prost(uint64, optional, tag = "1")]
    pub score: Option<u64>,
    #[prost(message, optional, tag = "2")]
    pub user: Option<User>,
    #[prost(uint64, optional, tag = "3")]
    pub rank: Option<u64>,
    #[prost(uint64, optional, tag = "4")]
    pub delta: Option<u64>,
    #[prost(bool, optional, tag = "5")]
    pub is_hidden: Option<bool>,
    #[prost(string, optional, tag = "6")]
    pub score_description: Option<String>,
    #[prost(string, optional, tag = "7")]
    pub exactly_score: Option<String>,
}

#[derive(Clone, PartialEq, ProstMessage)]
pub struct MemberMessage {
    #[prost(message, optional, tag = "1")]
    pub common: Option<Common>,
    #[prost(message, optional, tag = "2")]
    pub user: Option<User>,
    #[prost(uint64, optional, tag = "3")]
    pub member_count: Option<u64>,
    #[prost(message, optional, tag = "4")]
    pub operator: Option<User>,
    #[prost(bool, optional, tag = "5")]
    pub is_set_to_admin: Option<bool>,
    #[prost(bool, optional, tag = "6")]
    pub is_top_user: Option<bool>,
    #[prost(uint64, optional, tag = "7")]
    pub rank_score: Option<u64>,
    #[prost(uint64, optional, tag = "8")]
    pub top_user_no: Option<u64>,
    #[prost(uint64, optional, tag = "9")]
    pub enter_type: Option<u64>,
    #[prost(uint64, optional, tag = "10")]
    pub action: Option<u64>,
    #[prost(string, optional, tag = "11")]
    pub action_description: Option<String>,
    #[prost(uint64, optional, tag = "12")]
    pub user_id: Option<u64>,
    #[prost(string, optional, tag = "14")]
    pub pop_str: Option<String>,
    #[prost(message, optional, tag = "18")]
    pub anchor_display_text: Option<Text>,
}

#[derive(Clone, PartialEq, ProstMessage)]
pub struct InRoomBannerMessage {
    #[prost(message, optional, tag = "1")]
    pub common: Option<Common>,
    // Current versions have used both a JSON string and an opaque bytes field.
    // Bytes accepts both wire forms without imposing UTF-8 validation.
    #[prost(bytes = "vec", optional, tag = "2")]
    pub banner_data: Option<Vec<u8>>,
    #[prost(int32, optional, tag = "3")]
    pub position: Option<i32>,
    #[prost(int32, optional, tag = "4")]
    pub action_type: Option<i32>,
    #[prost(string, optional, tag = "5")]
    pub container_url: Option<String>,
    #[prost(string, optional, tag = "6")]
    pub lynx_container_url: Option<String>,
    #[prost(int32, optional, tag = "7")]
    pub container_type: Option<i32>,
    #[prost(int32, optional, tag = "8")]
    pub op_type: Option<i32>,
}

#[derive(Clone, PartialEq, ProstMessage)]
pub struct RoomStatsMessage {
    #[prost(message, optional, tag = "1")]
    pub common: Option<Common>,
    #[prost(string, optional, tag = "2")]
    pub display_short: Option<String>,
    #[prost(string, optional, tag = "3")]
    pub display_middle: Option<String>,
    #[prost(string, optional, tag = "4")]
    pub display_long: Option<String>,
    #[prost(int64, optional, tag = "5")]
    pub display_value: Option<i64>,
    #[prost(int64, optional, tag = "6")]
    pub display_version: Option<i64>,
    #[prost(bool, optional, tag = "7")]
    pub incremental: Option<bool>,
    #[prost(bool, optional, tag = "8")]
    pub is_hidden: Option<bool>,
    #[prost(int64, optional, tag = "9")]
    pub total: Option<i64>,
    #[prost(int64, optional, tag = "10")]
    pub display_type: Option<i64>,
}

#[derive(Clone, PartialEq, ProstMessage)]
pub struct RanklistHourEntranceMessage {
    #[prost(message, optional, tag = "1")]
    pub common: Option<Common>,
    #[prost(message, optional, tag = "2")]
    pub info: Option<RanklistHourEntrance>,
}

#[derive(Clone, PartialEq, Eq, ProstMessage, serde::Serialize, serde::Deserialize)]
pub struct RanklistHourEntrance {
    #[prost(message, repeated, tag = "1")]
    pub global_infos: Vec<RanklistHourEntranceInfo>,
    #[prost(message, repeated, tag = "2")]
    pub default_global_infos: Vec<RanklistHourEntranceInfo>,
    #[prost(message, repeated, tag = "3")]
    pub vertical_infos: Vec<RanklistHourEntranceInfo>,
    #[prost(message, repeated, tag = "4")]
    pub default_vertical_infos: Vec<RanklistHourEntranceInfo>,
}

#[derive(Clone, PartialEq, Eq, ProstMessage, serde::Serialize, serde::Deserialize)]
pub struct RanklistHourEntranceInfo {
    #[prost(message, repeated, tag = "1")]
    pub details: Vec<RanklistHourEntranceDetail>,
}

#[derive(Clone, PartialEq, Eq, ProstMessage, serde::Serialize, serde::Deserialize)]
pub struct RanklistHourEntranceDetail {
    #[prost(message, repeated, tag = "1")]
    pub pages: Vec<RanklistHourEntrancePage>,
    #[prost(int32, tag = "2")]
    pub ranklist_type: i32,
    #[prost(string, tag = "3")]
    pub title: String,
    #[prost(string, tag = "4")]
    pub ranklist_extra: String,
    #[prost(string, tag = "5")]
    pub entrance_extra: String,
    #[prost(string, tag = "6")]
    pub schema: String,
    #[prost(string, tag = "7")]
    pub icon_url: String,
}

#[derive(Clone, PartialEq, Eq, ProstMessage, serde::Serialize, serde::Deserialize)]
pub struct RanklistHourEntrancePage {
    #[prost(string, tag = "1")]
    pub content: String,
    #[prost(string, tag = "2")]
    pub background_color: String,
    #[prost(int64, tag = "3")]
    pub show_times: i64,
    #[prost(int32, tag = "4")]
    pub content_type: i32,
}

#[derive(Clone, PartialEq, ProstMessage)]
pub struct RoomRankMessage {
    #[prost(message, optional, tag = "1")]
    pub common: Option<Common>,
    #[prost(message, repeated, tag = "2")]
    pub ranks: Vec<RoomRankEntry>,
}

#[derive(Clone, PartialEq, ProstMessage)]
pub struct RoomRankEntry {
    #[prost(message, optional, tag = "1")]
    pub user: Option<User>,
    #[prost(string, tag = "2")]
    pub score_str: String,
    #[prost(bool, tag = "3")]
    pub profile_hidden: bool,
}

#[derive(Clone, PartialEq, ProstMessage)]
pub struct LikeMessage {
    #[prost(message, optional, tag = "1")]
    pub common: Option<Common>,
    #[prost(uint64, optional, tag = "2")]
    pub count: Option<u64>,
    #[prost(uint64, optional, tag = "3")]
    pub total: Option<u64>,
    #[prost(message, optional, tag = "5")]
    pub user: Option<User>,
    #[prost(string, optional, tag = "10")]
    pub scene: Option<String>,
}

#[derive(Clone, PartialEq, ProstMessage)]
pub struct SocialMessage {
    #[prost(message, optional, tag = "1")]
    pub common: Option<Common>,
    #[prost(message, optional, tag = "2")]
    pub user: Option<User>,
    #[prost(uint64, optional, tag = "3")]
    pub share_type: Option<u64>,
    #[prost(uint64, optional, tag = "4")]
    pub action: Option<u64>,
    #[prost(string, optional, tag = "5")]
    pub share_target: Option<String>,
    #[prost(uint64, optional, tag = "6")]
    pub follow_count: Option<u64>,
}

#[derive(Clone, PartialEq, ProstMessage)]
pub struct GiftMessage {
    #[prost(message, optional, tag = "1")]
    pub common: Option<Common>,
    #[prost(uint64, optional, tag = "2")]
    pub gift_id: Option<u64>,
    #[prost(uint64, optional, tag = "3")]
    pub fan_ticket_count: Option<u64>,
    #[prost(uint64, optional, tag = "4")]
    pub group_count: Option<u64>,
    #[prost(uint64, optional, tag = "5")]
    pub repeat_count: Option<u64>,
    #[prost(uint64, optional, tag = "6")]
    pub combo_count: Option<u64>,
    #[prost(message, optional, tag = "7")]
    pub user: Option<User>,
    #[prost(message, optional, tag = "8")]
    pub to_user: Option<User>,
    #[prost(int32, optional, tag = "9")]
    pub repeat_end: Option<i32>,
    #[prost(string, optional, tag = "11")]
    pub group_id: Option<String>,
    #[prost(string, optional, tag = "16")]
    pub log_id: Option<String>,
    #[prost(message, optional, tag = "15")]
    pub gift: Option<GiftStruct>,
    #[prost(string, optional, tag = "29")]
    pub total_count: Option<String>,
    #[prost(bool, optional, tag = "25")]
    pub display_for_self: Option<bool>,
}

#[derive(Clone, PartialEq, ProstMessage)]
pub struct GiftMessageText {
    #[prost(message, optional, tag = "1")]
    pub common: Option<Common>,
    #[prost(uint64, optional, tag = "2")]
    pub gift_id: Option<u64>,
    #[prost(string, optional, tag = "3")]
    pub fan_ticket_count: Option<String>,
    #[prost(string, optional, tag = "4")]
    pub group_count: Option<String>,
    #[prost(string, optional, tag = "5")]
    pub repeat_count: Option<String>,
    #[prost(string, optional, tag = "6")]
    pub combo_count: Option<String>,
    #[prost(message, optional, tag = "7")]
    pub user: Option<User>,
    #[prost(message, optional, tag = "8")]
    pub to_user: Option<User>,
    #[prost(int32, optional, tag = "9")]
    pub repeat_end: Option<i32>,
    #[prost(string, optional, tag = "11")]
    pub group_id: Option<String>,
    #[prost(string, optional, tag = "16")]
    pub log_id: Option<String>,
    #[prost(message, optional, tag = "15")]
    pub gift: Option<GiftStruct>,
    #[prost(string, optional, tag = "29")]
    pub total_count: Option<String>,
    #[prost(bool, optional, tag = "25")]
    pub display_for_self: Option<bool>,
}

#[derive(Clone, PartialEq, ProstMessage)]
pub struct GiftStruct {
    #[prost(string, optional, tag = "2")]
    pub describe: Option<String>,
    #[prost(uint64, optional, tag = "5")]
    pub id: Option<u64>,
    #[prost(bool, optional, tag = "9")]
    pub for_fansclub: Option<bool>,
    #[prost(bool, optional, tag = "10")]
    pub combo: Option<bool>,
    #[prost(uint32, optional, tag = "11")]
    pub r#type: Option<u32>,
    #[prost(uint32, optional, tag = "12")]
    pub diamond_count: Option<u32>,
    #[prost(string, optional, tag = "16")]
    pub name: Option<String>,
    #[prost(string, optional, tag = "17")]
    pub region: Option<String>,
    #[prost(string, optional, tag = "18")]
    pub manual: Option<String>,
}

#[derive(Clone, PartialEq, ProstMessage)]
pub struct GiftSortMessage {
    #[prost(message, optional, tag = "1")]
    pub common: Option<Common>,
    #[prost(uint32, optional, tag = "2")]
    pub sort_type: Option<u32>,
    #[prost(string, optional, tag = "4")]
    pub scene: Option<String>,
}

#[derive(Clone, PartialEq, ProstMessage)]
pub struct RoomDataSyncMessage {
    #[prost(message, optional, tag = "1")]
    pub common: Option<Common>,
    #[prost(bytes = "vec", optional, tag = "2")]
    pub room_id: Option<Vec<u8>>,
    #[prost(bytes = "vec", optional, tag = "3")]
    pub sync_key: Option<Vec<u8>>,
    #[prost(bytes = "vec", optional, tag = "4")]
    pub version: Option<Vec<u8>>,
    #[prost(bytes = "vec", optional, tag = "5")]
    pub payload: Option<Vec<u8>>,
    #[prost(bytes = "vec", optional, tag = "6")]
    pub biz_log_id: Option<Vec<u8>>,
}

#[derive(Clone, PartialEq, ProstMessage)]
pub struct RoomDataSyncNumericMessage {
    #[prost(message, optional, tag = "1")]
    pub common: Option<Common>,
    #[prost(uint64, optional, tag = "2")]
    pub room_id: Option<u64>,
    #[prost(string, optional, tag = "3")]
    pub sync_key: Option<String>,
    #[prost(uint64, optional, tag = "4")]
    pub version: Option<u64>,
    #[prost(bytes = "vec", optional, tag = "5")]
    pub payload: Option<Vec<u8>>,
    #[prost(string, optional, tag = "6")]
    pub biz_log_id: Option<String>,
}

#[derive(Clone, PartialEq, ProstMessage)]
pub struct LowPcuGuideMessage {
    #[prost(message, optional, tag = "1")]
    pub common: Option<Common>,
    #[prost(bytes = "vec", optional, tag = "2")]
    pub guide_data: Option<Vec<u8>>,
}

#[derive(Clone, PartialEq, ProstMessage)]
pub struct LowPcuGuideChatMessage {
    #[prost(message, optional, tag = "1")]
    pub common: Option<Common>,
    #[prost(bytes = "vec", optional, tag = "2")]
    pub chat_data: Option<Vec<u8>>,
}

#[derive(Clone, PartialEq, ProstMessage)]
pub struct ResidentGuestMessage {
    #[prost(message, optional, tag = "1")]
    pub common: Option<Common>,
    #[prost(uint32, optional, tag = "2")]
    pub resident_count: Option<u32>,
}

#[derive(Clone, PartialEq, ProstMessage)]
pub struct RoomCommentTopicMessage {
    #[prost(message, optional, tag = "1")]
    pub common: Option<Common>,
    #[prost(bytes = "vec", optional, tag = "2")]
    pub topic_data: Option<Vec<u8>>,
    #[prost(uint32, optional, tag = "3")]
    pub count: Option<u32>,
    #[prost(bytes = "vec", optional, tag = "4")]
    pub comments: Option<Vec<u8>>,
}
