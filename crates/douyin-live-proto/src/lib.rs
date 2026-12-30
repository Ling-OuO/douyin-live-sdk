mod generated;
mod room_events;

pub use generated::*;
pub use room_events::*;

use flate2::read::GzDecoder;
use prost::Message as ProstMessage;
use serde::{Deserialize, Serialize};
use std::io::Read;
use thiserror::Error;

pub const DEFAULT_MAX_FRAME_BYTES: usize = 2 * 1024 * 1024;
pub const DEFAULT_MAX_DECOMPRESSED_BYTES: usize = 8 * 1024 * 1024;

/// Wire-level business methods documented by the pinned public protocol reference.
///
/// Typed decoders are tried first. Methods in this inventory that do not yet have
/// a stable field mapping are emitted as [`RawEvent::KnownOpaque`] with bounded
/// wire-field summaries instead of being misclassified as unknown methods.
pub const REFERENCE_METHODS: &[&str] = &[
    "WebcastActivityEmojiGroupsMessage",
    "WebcastAnchorLinkmicSilenceMessage",
    "WebcastAssetEffectUtilMessage",
    "WebcastAssetMessage",
    "WebcastAudioBgImgMessage",
    "WebcastAudioChatMessage",
    "WebcastBackupSeiMessage",
    "WebcastBattleAuxiliaryMessage",
    "WebcastBattleEffectContainerMessage",
    "WebcastBattleEndPunishMessage",
    "WebcastBattlePowerContainerMessage",
    "WebcastBattleRankSeasonMessage",
    "WebcastBattleStatusMessage",
    "WebcastBattleStealDragonMessage",
    "WebcastBattleTeamTaskMessage",
    "WebcastBattleUpdatePropCardTaskMessage",
    "WebcastBindingGiftMessage",
    "WebcastChatLikeMessage",
    "WebcastChatMessage",
    "WebcastCommonDotMessage",
    "WebcastCommonToastMessage",
    "WebcastControlMessage",
    "WebcastDecorationModifyMethod",
    "WebcastDecorationUpdateMessage",
    "WebcastEmojiChatMessage",
    "WebcastExhibitionChatMessage",
    "WebcastFansclubMessage",
    "WebcastGiftEffectGameMessage",
    "WebcastGiftMessage",
    "WebcastGiftPlayEventMessage",
    "WebcastGiftSortMessage",
    "WebcastGiftUpdateMessage",
    "WebcastHighlightCommentMessage",
    "WebcastHotChatMessage",
    "WebcastHotRoomMessage",
    "WebcastInRoomBannerMessage",
    "WebcastInteractEffectMessage",
    "WebcastItemShareMessage",
    "WebcastLightGiftMessage",
    "WebcastLikeMessage",
    "WebcastLinkMessage",
    "WebcastLinkMicMethod",
    "WebcastLinkSettingNotifyMessage",
    "WebcastLinkerContributeMessage",
    "WebcastLinkmicArmiesMethod",
    "WebcastLinkmicBattleFinishMethod",
    "WebcastLinkmicBattleMethod",
    "WebcastLinkmicPlayModeUpdateScoreMessage",
    "WebcastLinkmicPlaymodeMessage",
    "WebcastLinkmicProfitMessage",
    "WebcastLotteryDrawResultEventMessage",
    "WebcastLotteryEventNewMessage",
    "WebcastLowPcuGuideMessage",
    "WebcastLuckyBoxEndMessage",
    "WebcastLuckyBoxMessage",
    "WebcastLuckyBoxRewardMessage",
    "WebcastLuckyBoxTempStatusMessage",
    "WebcastMemberMessage",
    "WebcastNotifyEffectMessage",
    "WebcastPreviewCjRpMessage",
    "WebcastPrivilegeScreenChatMessage",
    "WebcastPrizeNoticeMessage",
    "WebcastProfitGameStatusMessage",
    "WebcastProfitInteractionScoreMessage",
    "WebcastRanklistAwardMessage",
    "WebcastRanklistHourEntranceMessage",
    "WebcastResidentGuestMessage",
    "WebcastRoomCommentTopicMessage",
    "WebcastRoomDataSyncMessage",
    "WebcastRoomIndicatorMessage",
    "WebcastRoomMessage",
    "WebcastRoomNotifyMessage",
    "WebcastRoomRankMessage",
    "WebcastRoomStatsMessage",
    "WebcastRoomStreamAdaptationMessage",
    "WebcastRoomUserSeqMessage",
    "WebcastScreenChatMessage",
    "WebcastSocialMessage",
    "WebcastTaskCenterEntranceMessage",
    "WebcastToastMessage",
    "WebcastTopEffectMessage",
    "WebcastUserPrivilegeChangeMessage",
];

#[derive(Debug, Clone)]
pub struct DecoderConfig {
    pub max_frame_bytes: usize,
    pub max_decompressed_bytes: usize,
    pub allow_gzip_magic_sniffing: bool,
}

impl Default for DecoderConfig {
    fn default() -> Self {
        Self {
            max_frame_bytes: DEFAULT_MAX_FRAME_BYTES,
            max_decompressed_bytes: DEFAULT_MAX_DECOMPRESSED_BYTES,
            allow_gzip_magic_sniffing: true,
        }
    }
}

#[derive(Debug, Error, Clone, PartialEq, Eq)]
pub enum ProtocolError {
    #[error("frame exceeds configured limit: {actual} > {limit} bytes")]
    FrameTooLarge { actual: usize, limit: usize },
    #[error("push frame protobuf decode failed: {0}")]
    FrameDecode(String),
    #[error("response protobuf decode failed: {0}")]
    ResponseDecode(String),
    #[error("message payload decode failed for {method}: {reason}")]
    MessageDecode { method: String, reason: String },
    #[error("unsupported compression type: {0}")]
    UnsupportedCompression(String),
    #[error("gzip decode failed: {0}")]
    InvalidGzip(String),
    #[error("decompressed payload exceeds configured limit: {actual} > {limit} bytes")]
    DecompressedTooLarge { actual: usize, limit: usize },
    #[error("gzip payload arrived without an explicit compression header")]
    ImplicitGzipNotAllowed,
}

#[derive(Debug, Clone, PartialEq)]
pub enum DecodedFrame {
    Heartbeat,
    Ack {
        log_id: u64,
        payload: Vec<u8>,
    },
    Response {
        frame: PushFrame,
        response: Box<Response>,
        compressed: bool,
        decompressed_len: usize,
    },
    Unknown {
        payload_type: String,
        payload_len: usize,
    },
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum RawEvent {
    Chat {
        user: RawUser,
        content: String,
        event_time: u64,
        rtf_content: Option<RawText>,
    },
    EmojiChat {
        user: RawUser,
        emoji_id: u64,
        default_content: String,
    },
    FansClub {
        user: RawUser,
        event_type: i32,
        content: String,
    },
    Control {
        status: i32,
    },
    Member {
        user: RawUser,
        #[serde(flatten)]
        details: Box<MemberDetails>,
    },
    Banner(Banner),
    RoomStats(RoomStats),
    RoomUserSeq(RoomUserSeq),
    RanklistHourEntrance(RanklistHourEntrance),
    RoomRank {
        ranks: Vec<RankEntry<RawUser>>,
    },
    Like {
        #[serde(skip_serializing_if = "Option::is_none")]
        user: Option<RawUser>,
        #[serde(skip_serializing_if = "Option::is_none")]
        count: Option<u64>,
        #[serde(skip_serializing_if = "Option::is_none")]
        total: Option<u64>,
        #[serde(skip_serializing_if = "Option::is_none")]
        scene: Option<String>,
    },
    Social {
        #[serde(skip_serializing_if = "Option::is_none")]
        user: Option<RawUser>,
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
    Unknown {
        method: String,
        payload_len: usize,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RawUser {
    pub id: String,
    pub short_id: String,
    pub nickname: String,
    pub avatar: Option<String>,
    pub sec_uid: Option<String>,
    pub pay_level: i64,
    pub fans_club: Option<RawFansClub>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RawFansClub {
    pub name: String,
    pub level: i32,
    pub status: i32,
    pub anchor_id: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RawText {
    pub default_pattern: String,
    pub pieces: Vec<String>,
}

pub fn encode_heartbeat() -> Vec<u8> {
    PushFrame {
        payload_type: "hb".to_string(),
        ..Default::default()
    }
    .encode_to_vec()
}

pub fn encode_ack(log_id: u64, internal_ext: &str) -> Vec<u8> {
    PushFrame {
        log_id,
        payload_type: "ack".to_string(),
        payload: internal_ext.as_bytes().to_vec(),
        ..Default::default()
    }
    .encode_to_vec()
}

pub fn decode_frame(bytes: &[u8], config: &DecoderConfig) -> Result<DecodedFrame, ProtocolError> {
    if bytes.len() > config.max_frame_bytes {
        return Err(ProtocolError::FrameTooLarge {
            actual: bytes.len(),
            limit: config.max_frame_bytes,
        });
    }

    let frame =
        PushFrame::decode(bytes).map_err(|error| ProtocolError::FrameDecode(error.to_string()))?;

    match frame.payload_type.as_str() {
        "hb" => return Ok(DecodedFrame::Heartbeat),
        "ack" => {
            return Ok(DecodedFrame::Ack {
                log_id: frame.log_id,
                payload: frame.payload.clone(),
            })
        }
        "msg" | "push" | "" => {}
        other => {
            return Ok(DecodedFrame::Unknown {
                payload_type: other.to_string(),
                payload_len: frame.payload.len(),
            })
        }
    }

    let compression = frame
        .headers_list
        .iter()
        .find(|header| header.key.eq_ignore_ascii_case("compress_type"))
        .map(|header| header.value.as_str());
    let has_gzip_magic = frame.payload.starts_with(&[0x1f, 0x8b]);
    let use_gzip = match compression {
        Some(value) if value.eq_ignore_ascii_case("gzip") => true,
        Some(value) if value.is_empty() || value.eq_ignore_ascii_case("none") => false,
        Some(value) => return Err(ProtocolError::UnsupportedCompression(value.to_string())),
        None if has_gzip_magic && !config.allow_gzip_magic_sniffing => {
            return Err(ProtocolError::ImplicitGzipNotAllowed)
        }
        None => has_gzip_magic,
    };

    let (payload, decompressed_len, compressed) = if use_gzip {
        let decompressed = bounded_gunzip(&frame.payload, config.max_decompressed_bytes)?;
        let len = decompressed.len();
        (decompressed, len, true)
    } else {
        let len = frame.payload.len();
        (frame.payload.clone(), len, false)
    };

    let response = Response::decode(payload.as_slice())
        .map_err(|error| ProtocolError::ResponseDecode(error.to_string()))?;

    Ok(DecodedFrame::Response {
        frame,
        response: Box::new(response),
        compressed,
        decompressed_len,
    })
}

fn decode_payload<T: ProstMessage + Default>(
    method: &str,
    payload: &[u8],
) -> Result<T, ProtocolError> {
    T::decode(payload).map_err(|error| ProtocolError::MessageDecode {
        method: method.to_owned(),
        reason: error.to_string(),
    })
}

pub fn decode_message_payload(method: &str, payload: &[u8]) -> Result<RawEvent, ProtocolError> {
    match method {
        "WebcastChatMessage" => {
            let message: ChatMessage = decode_payload(method, payload)?;
            Ok(RawEvent::Chat {
                user: raw_user(message.user.as_ref()),
                content: message.content,
                event_time: message.event_time,
                rtf_content: message.rtf_content.as_ref().map(raw_text),
            })
        }
        "WebcastEmojiChatMessage" => {
            let message: EmojiChatMessage = decode_payload(method, payload)?;
            Ok(RawEvent::EmojiChat {
                user: raw_user(message.user.as_ref()),
                emoji_id: message.emoji_id,
                default_content: message.default_content,
            })
        }
        "WebcastFansclubMessage" => {
            let message: FansclubMessage = decode_payload(method, payload)?;
            Ok(RawEvent::FansClub {
                user: raw_user(message.user.as_ref()),
                event_type: message.r#type,
                content: message.content,
            })
        }
        "WebcastControlMessage" => {
            let message: ControlMessage = decode_payload(method, payload)?;
            Ok(RawEvent::Control {
                status: message.status,
            })
        }
        "WebcastRoomUserSeqMessage" => {
            let message: RoomUserSeqMessage = decode_payload(method, payload)?;
            Ok(RawEvent::RoomUserSeq(RoomUserSeq {
                total: message.total,
                total_user: message.total_user,
                online_user_for_anchor: message.online_user_for_anchor,
                ranks_list: message.ranks_list.into_iter().map(Into::into).collect(),
                seats_list: message.seats_list.into_iter().map(Into::into).collect(),
                pop_str: message.pop_str,
                popularity: message.popularity,
                total_user_str: message.total_user_str,
                total_str: message.total_str,
                total_pv_for_anchor: message.total_pv_for_anchor,
                up_right_stats_str: message.up_right_stats_str,
                up_right_stats_str_complete: message.up_right_stats_str_complete,
            }))
        }
        "WebcastMemberMessage" => {
            let message: MemberMessage = decode_payload(method, payload)?;
            let mut user = raw_user(message.user.as_ref());
            let user_id = message.user_id.map(|id| id.to_string());
            if user.id.is_empty() || user.id == "0" {
                user.id = user_id.clone().unwrap_or_default();
            }
            Ok(RawEvent::Member {
                user,
                details: Box::new(MemberDetails {
                    member_count: message.member_count,
                    enter_type: message.enter_type,
                    action: message.action,
                    action_description: message.action_description,
                    user_id,
                    is_set_to_admin: message.is_set_to_admin,
                    is_top_user: message.is_top_user,
                    rank_score: message.rank_score,
                    top_user_no: message.top_user_no,
                    pop_str: message.pop_str,
                    anchor_display_text: message.anchor_display_text.as_ref().map(raw_text),
                    description: message
                        .common
                        .map(|common| common.describe)
                        .filter(|description| !description.is_empty()),
                }),
            })
        }
        "WebcastInRoomBannerMessage" => {
            let message: InRoomBannerMessage = decode_payload(method, payload)?;
            Ok(RawEvent::Banner(message.into()))
        }
        "WebcastRoomStatsMessage" => {
            let message: RoomStatsMessage = decode_payload(method, payload)?;
            Ok(RawEvent::RoomStats(RoomStats {
                display_short: message.display_short,
                display_middle: message.display_middle,
                display_long: message.display_long,
                display_value: message.display_value,
                display_version: message.display_version,
                incremental: message.incremental,
                is_hidden: message.is_hidden,
                total: message.total,
                display_type: message.display_type,
            }))
        }
        "WebcastRanklistHourEntranceMessage" => {
            let message: RanklistHourEntranceMessage = decode_payload(method, payload)?;
            Ok(RawEvent::RanklistHourEntrance(
                message.info.unwrap_or_default(),
            ))
        }
        "WebcastRoomRankMessage" => {
            let message: RoomRankMessage = decode_payload(method, payload)?;
            Ok(RawEvent::RoomRank {
                ranks: message
                    .ranks
                    .into_iter()
                    .map(|entry| RankEntry {
                        user: entry
                            .user
                            .as_ref()
                            .filter(|_| !entry.profile_hidden)
                            .map(|user| raw_user(Some(user))),
                        score_str: entry.score_str,
                        profile_hidden: entry.profile_hidden,
                    })
                    .collect(),
            })
        }
        "WebcastLikeMessage" => {
            let message: LikeMessage = decode_payload(method, payload)?;
            Ok(RawEvent::Like {
                user: message.user.as_ref().map(|user| raw_user(Some(user))),
                count: message.count,
                total: message.total,
                scene: message.scene,
            })
        }
        "WebcastSocialMessage" => {
            let message: SocialMessage = decode_payload(method, payload)?;
            Ok(RawEvent::Social {
                user: message.user.as_ref().map(|user| raw_user(Some(user))),
                share_type: message.share_type,
                action: message.action,
                share_target: message.share_target,
                follow_count: message.follow_count,
            })
        }
        "WebcastGiftMessage" => {
            if let Ok(message) = GiftMessage::decode(payload) {
                Ok(RawEvent::Gift(Box::new(message.into())))
            } else {
                let message: GiftMessageText = decode_payload(method, payload)?;
                Ok(RawEvent::Gift(Box::new(message.into())))
            }
        }
        "WebcastGiftSortMessage" => {
            let message: GiftSortMessage = decode_payload(method, payload)?;
            Ok(RawEvent::GiftSort(message.into()))
        }
        "WebcastRoomDataSyncMessage" => {
            if let Ok(message) = RoomDataSyncNumericMessage::decode(payload) {
                Ok(RawEvent::RoomDataSync(room_data_sync_from_numeric_parts(
                    message.room_id,
                    message.sync_key,
                    message.version,
                    message.payload,
                    message.biz_log_id,
                )))
            } else {
                let message: RoomDataSyncMessage = decode_payload(method, payload)?;
                Ok(RawEvent::RoomDataSync(room_data_sync_from_parts(
                    message.room_id,
                    message.sync_key,
                    message.version,
                    message.payload,
                    message.biz_log_id,
                )))
            }
        }
        "WebcastLowPcuGuideMessage" => {
            let message: LowPcuGuideMessage = decode_payload(method, payload)?;
            Ok(RawEvent::LowPcuGuide(LowPcuGuide {
                guide_data: summarize_opaque_payload(message.guide_data),
            }))
        }
        "WebcastLowPcuGuideChatMessage" => {
            let message: LowPcuGuideChatMessage = decode_payload(method, payload)?;
            Ok(RawEvent::LowPcuGuideChat(LowPcuGuideChat {
                chat_data: summarize_opaque_payload(message.chat_data),
            }))
        }
        "WebcastResidentGuestMessage" => {
            let message: ResidentGuestMessage = decode_payload(method, payload)?;
            Ok(RawEvent::ResidentGuest(ResidentGuest {
                resident_count: message.resident_count,
            }))
        }
        "WebcastRoomCommentTopicMessage" => {
            let message: RoomCommentTopicMessage = decode_payload(method, payload)?;
            Ok(RawEvent::RoomCommentTopic(RoomCommentTopic {
                count: message.count,
                topic_data: summarize_opaque_payload(message.topic_data),
                comments: summarize_opaque_payload(message.comments),
            }))
        }
        other if is_reference_method(other) => {
            let fields =
                summarize_wire_fields(payload).map_err(|reason| ProtocolError::MessageDecode {
                    method: other.to_string(),
                    reason,
                })?;
            Ok(RawEvent::KnownOpaque(KnownOpaque {
                method: other.to_string(),
                payload_len: payload.len(),
                fields,
            }))
        }
        other => Ok(RawEvent::Unknown {
            method: other.to_string(),
            payload_len: payload.len(),
        }),
    }
}

pub fn is_reference_method(method: &str) -> bool {
    REFERENCE_METHODS.contains(&method)
}

fn summarize_wire_fields(payload: &[u8]) -> Result<Vec<RawFieldSummary>, String> {
    let mut offset = 0usize;
    let mut fields = Vec::new();
    while offset < payload.len() {
        let key = read_varint(payload, &mut offset)?;
        if key == 0 {
            return Err("protobuf field key is zero".to_string());
        }
        let number = u32::try_from(key >> 3).map_err(|_| "protobuf field number overflow")?;
        let wire_type = (key & 7) as u8;
        if number == 0 {
            return Err("protobuf field number is zero".to_string());
        }
        let summary = match wire_type {
            0 => {
                let value = read_varint(payload, &mut offset)?;
                RawFieldSummary {
                    number,
                    wire_type,
                    len: 0,
                    varint: Some(value),
                    text: None,
                }
            }
            1 => {
                take_bytes(payload, &mut offset, 8)?;
                RawFieldSummary {
                    number,
                    wire_type,
                    len: 8,
                    varint: None,
                    text: None,
                }
            }
            2 => {
                let len = usize::try_from(read_varint(payload, &mut offset)?)
                    .map_err(|_| "protobuf length overflow".to_string())?;
                let bytes = take_bytes(payload, &mut offset, len)?;
                let text = (len <= 256)
                    .then(|| String::from_utf8(bytes.to_vec()).ok())
                    .flatten()
                    .filter(|value| !value.is_empty());
                RawFieldSummary {
                    number,
                    wire_type,
                    len,
                    varint: None,
                    text,
                }
            }
            5 => {
                take_bytes(payload, &mut offset, 4)?;
                RawFieldSummary {
                    number,
                    wire_type,
                    len: 4,
                    varint: None,
                    text: None,
                }
            }
            3 | 4 => return Err("protobuf groups are not supported".to_string()),
            _ => return Err(format!("unsupported protobuf wire type {wire_type}")),
        };
        fields.push(summary);
        if fields.len() > 256 {
            return Err("too many protobuf fields".to_string());
        }
    }
    Ok(fields)
}

fn read_varint(bytes: &[u8], offset: &mut usize) -> Result<u64, String> {
    let mut value = 0u64;
    for shift in (0..70).step_by(7) {
        let byte = *bytes
            .get(*offset)
            .ok_or_else(|| "truncated protobuf varint".to_string())?;
        *offset += 1;
        value |= u64::from(byte & 0x7f) << shift;
        if byte & 0x80 == 0 {
            return Ok(value);
        }
    }
    Err("protobuf varint overflow".to_string())
}

fn take_bytes<'a>(bytes: &'a [u8], offset: &mut usize, len: usize) -> Result<&'a [u8], String> {
    let end = offset
        .checked_add(len)
        .ok_or_else(|| "protobuf length overflow".to_string())?;
    let value = bytes
        .get(*offset..end)
        .ok_or_else(|| "truncated protobuf field".to_string())?;
    *offset = end;
    Ok(value)
}

pub fn bounded_gunzip(bytes: &[u8], limit: usize) -> Result<Vec<u8>, ProtocolError> {
    let decoder = GzDecoder::new(bytes);
    let mut limited = decoder.take((limit as u64).saturating_add(1));
    let mut output = Vec::new();
    limited
        .read_to_end(&mut output)
        .map_err(|error| ProtocolError::InvalidGzip(error.to_string()))?;
    if output.len() > limit {
        return Err(ProtocolError::DecompressedTooLarge {
            actual: output.len(),
            limit,
        });
    }
    Ok(output)
}

fn raw_user(user: Option<&User>) -> RawUser {
    let Some(user) = user else {
        return RawUser {
            id: String::new(),
            short_id: String::new(),
            nickname: String::new(),
            avatar: None,
            sec_uid: None,
            pay_level: 0,
            fans_club: None,
        };
    };

    let id = if user.id_str.is_empty() {
        user.id.to_string()
    } else {
        user.id_str.clone()
    };
    let fans_club = user
        .fans_club
        .as_ref()
        .and_then(|club| club.data.as_ref())
        .filter(|data| !data.club_name.is_empty() || data.level > 0)
        .map(|data| RawFansClub {
            name: data.club_name.clone(),
            level: data.level,
            status: data.user_fans_club_status,
            anchor_id: data.anchor_id.to_string(),
        });

    RawUser {
        id,
        short_id: user.short_id.to_string(),
        nickname: user.nick_name.clone(),
        avatar: user
            .avatar_thumb
            .as_ref()
            .and_then(|image| image.url_list.first())
            .cloned()
            .filter(|url| !url.is_empty()),
        sec_uid: (!user.sec_uid.is_empty()).then(|| user.sec_uid.clone()),
        pay_level: user
            .pay_grade
            .as_ref()
            .map(|grade| grade.level)
            .unwrap_or(0),
        fans_club,
    }
}

fn raw_text(text: &Text) -> RawText {
    RawText {
        default_pattern: text.default_pattern.clone(),
        pieces: text
            .pieces_list
            .iter()
            .filter(|piece| !piece.string_value.is_empty())
            .map(|piece| piece.string_value.clone())
            .collect(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use flate2::write::GzEncoder;
    use flate2::Compression;
    use std::io::Write;

    fn gzip(bytes: &[u8]) -> Vec<u8> {
        let mut encoder = GzEncoder::new(Vec::new(), Compression::default());
        encoder.write_all(bytes).unwrap();
        encoder.finish().unwrap()
    }

    fn frame_with_response(response: &Response) -> Vec<u8> {
        PushFrame {
            log_id: 42,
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

    #[test]
    fn heartbeat_round_trip() {
        let bytes = encode_heartbeat();
        assert_eq!(bytes, vec![0x3a, 0x02, b'h', b'b']);
        assert_eq!(
            decode_frame(&bytes, &DecoderConfig::default()).unwrap(),
            DecodedFrame::Heartbeat
        );
    }

    #[test]
    fn ack_round_trip() {
        let bytes = encode_ack(7, "internal");
        assert!(matches!(
            decode_frame(&bytes, &DecoderConfig::default()).unwrap(),
            DecodedFrame::Ack { log_id: 7, .. }
        ));
    }

    #[test]
    fn gzip_response_and_chat_decode() {
        let chat = ChatMessage {
            user: Some(User {
                id: 99,
                nick_name: "小A".to_string(),
                fans_club: Some(FansClub {
                    data: Some(FansClubData {
                        club_name: "星光".to_string(),
                        level: 9,
                        user_fans_club_status: 1,
                        anchor_id: 123,
                        ..Default::default()
                    }),
                    ..Default::default()
                }),
                ..Default::default()
            }),
            content: "排队 晴天".to_string(),
            event_time: 1_798_700_004_900,
            ..Default::default()
        };
        let response = Response {
            messages_list: vec![Message {
                method: "WebcastChatMessage".to_string(),
                payload: chat.encode_to_vec(),
                msg_id: 8,
                ..Default::default()
            }],
            need_ack: true,
            internal_ext: "cursor-1".to_string(),
            ..Default::default()
        };
        let bytes = frame_with_response(&response);
        let decoded = decode_frame(&bytes, &DecoderConfig::default()).unwrap();
        let DecodedFrame::Response {
            response,
            compressed,
            ..
        } = decoded
        else {
            panic!("expected response frame");
        };
        assert!(compressed);
        assert!(response.need_ack);
        let event = decode_message_payload(
            &response.messages_list[0].method,
            &response.messages_list[0].payload,
        )
        .unwrap();
        let RawEvent::Chat { user, content, .. } = event else {
            panic!("expected chat");
        };
        assert_eq!(content, "排队 晴天");
        assert_eq!(user.nickname, "小A");
        assert_eq!(user.fans_club.unwrap().level, 9);
    }

    #[test]
    fn corrupt_gzip_is_explicit_error() {
        let frame = PushFrame {
            payload_type: "msg".to_string(),
            headers_list: vec![HeadersList {
                key: "compress_type".to_string(),
                value: "gzip".to_string(),
            }],
            payload: vec![0x1f, 0x8b, 0x00],
            ..Default::default()
        }
        .encode_to_vec();
        assert!(matches!(
            decode_frame(&frame, &DecoderConfig::default()),
            Err(ProtocolError::InvalidGzip(_))
        ));
    }

    #[test]
    fn explicit_none_does_not_sniff_gzip_and_sniffing_can_be_disabled() {
        let compressed_response = frame_with_response(&Response::default());
        let mut frame = PushFrame::decode(compressed_response.as_slice()).unwrap();
        frame.headers_list = vec![HeadersList {
            key: "compress_type".to_string(),
            value: "none".to_string(),
        }];
        assert!(matches!(
            decode_frame(&frame.encode_to_vec(), &DecoderConfig::default()),
            Err(ProtocolError::ResponseDecode(_))
        ));

        frame.headers_list.clear();
        let strict = DecoderConfig {
            allow_gzip_magic_sniffing: false,
            ..Default::default()
        };
        assert!(matches!(
            decode_frame(&frame.encode_to_vec(), &strict),
            Err(ProtocolError::ImplicitGzipNotAllowed)
        ));
    }

    #[test]
    fn decompression_bomb_limit_is_enforced() {
        let payload = gzip(&vec![0_u8; 1024]);
        assert!(matches!(
            bounded_gunzip(&payload, 32),
            Err(ProtocolError::DecompressedTooLarge { .. })
        ));
    }

    #[test]
    fn unknown_method_and_unknown_payload_type_are_preserved() {
        let event = decode_message_payload("WebcastNewThing", &[1, 2, 3]).unwrap();
        assert!(matches!(
            event,
            RawEvent::Unknown {
                method,
                payload_len: 3
            } if method == "WebcastNewThing"
        ));
        let frame = PushFrame {
            payload_type: "future".to_string(),
            payload: vec![1, 2],
            ..Default::default()
        }
        .encode_to_vec();
        assert_eq!(
            decode_frame(&frame, &DecoderConfig::default()).unwrap(),
            DecodedFrame::Unknown {
                payload_type: "future".to_string(),
                payload_len: 2
            }
        );
    }

    #[test]
    fn known_method_with_bad_payload_is_distinct_from_unknown() {
        let error = decode_message_payload("WebcastChatMessage", &[0xff]).unwrap_err();
        assert!(matches!(
            error,
            ProtocolError::MessageDecode { method, .. } if method == "WebcastChatMessage"
        ));
    }

    #[test]
    fn pinned_reference_inventory_is_complete_and_unique() {
        assert_eq!(REFERENCE_METHODS.len(), 82);
        for (index, method) in REFERENCE_METHODS.iter().enumerate() {
            assert!(is_reference_method(method));
            assert!(
                REFERENCE_METHODS[index + 1..]
                    .iter()
                    .all(|other| other != method),
                "duplicate reference method: {method}"
            );
        }
        assert!(is_reference_method("WebcastChatMessage"));
        assert!(is_reference_method("WebcastRoomStreamAdaptationMessage"));
        assert!(!is_reference_method("WebcastFutureMessage"));
    }

    #[test]
    fn frame_size_limit_is_checked_before_decode() {
        let config = DecoderConfig {
            max_frame_bytes: 4,
            ..Default::default()
        };
        assert!(matches!(
            decode_frame(&[0; 5], &config),
            Err(ProtocolError::FrameTooLarge { .. })
        ));
    }
}
