use douyin_live_proto::RawUser;
pub use douyin_live_proto::{
    Banner, BannerFormat, Gift, GiftInfo, GiftSort, KnownOpaque, LowPcuGuide, LowPcuGuideChat,
    MemberDetails, OpaquePayload, PayloadFormat, RankEntry, RanklistHourEntrance,
    RanklistHourEntranceDetail, RanklistHourEntranceInfo, RanklistHourEntrancePage, ResidentGuest,
    RoomCommentTopic, RoomDataSync, RoomStats, RoomUserSeq, RoomUserSeqContributor,
};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct User {
    pub id: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub short_id: Option<String>,
    pub nickname: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub avatar: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub sec_uid: Option<String>,
    #[serde(default, skip_serializing_if = "is_zero_i64")]
    pub pay_level: i64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fans_club: Option<FansClub>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub badges: Vec<Badge>,
}

impl From<RawUser> for User {
    fn from(value: RawUser) -> Self {
        Self {
            id: value.id,
            short_id: (!value.short_id.is_empty() && value.short_id != "0")
                .then_some(value.short_id),
            nickname: value.nickname,
            avatar: value.avatar,
            sec_uid: value.sec_uid,
            pay_level: value.pay_level,
            fans_club: value.fans_club.map(Into::into),
            badges: Vec::new(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FansClub {
    pub name: String,
    pub level: i32,
    pub status: i32,
    pub anchor_id: String,
}

impl From<douyin_live_proto::RawFansClub> for FansClub {
    fn from(value: douyin_live_proto::RawFansClub) -> Self {
        Self {
            name: value.name,
            level: value.level,
            status: value.status,
            anchor_id: value.anchor_id,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Badge {
    pub name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub level: Option<i32>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LiveStatus {
    Connecting,
    Live,
    Reconnecting,
    Ended,
    Stopped,
    Error,
    Unknown,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum EventKind {
    Chat {
        user: User,
        content: String,
        #[serde(default, skip_serializing_if = "is_false")]
        sticker: bool,
        #[serde(skip_serializing_if = "Option::is_none")]
        emoji_id: Option<u64>,
        #[serde(skip_serializing_if = "Option::is_none")]
        event_time_ms: Option<i64>,
    },
    FansClub {
        user: User,
        event_type: i32,
        content: String,
    },
    Member {
        user: User,
        #[serde(flatten)]
        details: Box<MemberDetails>,
    },
    Banner(Banner),
    RoomStats(RoomStats),
    RoomUserSeq(RoomUserSeq),
    RanklistHourEntrance(RanklistHourEntrance),
    RoomRank {
        ranks: Vec<RankEntry<User>>,
    },
    Like {
        #[serde(skip_serializing_if = "Option::is_none")]
        user: Option<User>,
        #[serde(skip_serializing_if = "Option::is_none")]
        count: Option<u64>,
        #[serde(skip_serializing_if = "Option::is_none")]
        total: Option<u64>,
        #[serde(skip_serializing_if = "Option::is_none")]
        scene: Option<String>,
    },
    Social {
        #[serde(skip_serializing_if = "Option::is_none")]
        user: Option<User>,
        #[serde(skip_serializing_if = "Option::is_none")]
        share_type: Option<u64>,
        #[serde(skip_serializing_if = "Option::is_none")]
        action: Option<u64>,
        #[serde(skip_serializing_if = "Option::is_none")]
        share_target: Option<String>,
        #[serde(skip_serializing_if = "Option::is_none")]
        follow_count: Option<u64>,
    },
    Gift(Box<Gift>),
    GiftSort(GiftSort),
    RoomDataSync(RoomDataSync),
    LowPcuGuide(LowPcuGuide),
    LowPcuGuideChat(LowPcuGuideChat),
    ResidentGuest(ResidentGuest),
    RoomCommentTopic(RoomCommentTopic),
    KnownOpaque(KnownOpaque),
    LiveStatus {
        status: LiveStatus,
        reason: String,
        #[serde(skip_serializing_if = "Option::is_none")]
        previous: Option<LiveStatus>,
    },
    Unknown {
        method: String,
        payload_len: usize,
    },
    ProtocolError {
        method: String,
        error: String,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EventEnvelope {
    pub id: String,
    pub room_id: String,
    pub timestamp: i64,
    pub received_at: i64,
    pub kind: EventKind,
}

fn is_zero_i64(value: &i64) -> bool {
    *value == 0
}

fn is_false(value: &bool) -> bool {
    !*value
}
