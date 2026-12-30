use serde::{Deserialize, Serialize};
use std::collections::VecDeque;

use crate::events::{EventEnvelope, EventKind};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Badge {
    pub name: String,
    pub level: i64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Source {
    Userscript,
    Dyhub,
    Native,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NormalizedDanmaku {
    #[serde(default)]
    pub room_id: String,
    pub nick: String,
    pub badge: Option<Badge>,
    pub text: String,
    pub ts: i64,
    pub source: Source,
}

impl NormalizedDanmaku {
    /// Converts a standardized native Chat event into the input contract used
    /// by the existing song/blindbox router.
    pub fn from_event(event: &EventEnvelope) -> Option<Self> {
        let EventKind::Chat {
            user,
            content,
            event_time_ms,
            ..
        } = &event.kind
        else {
            return None;
        };
        let text = strip_emoji_placeholders(content).trim().to_string();
        if text.is_empty() {
            return None;
        }
        Some(Self {
            room_id: event.room_id.clone(),
            nick: user.nickname.clone(),
            badge: user.fans_club.as_ref().map(|club| Badge {
                name: club.name.clone(),
                level: i64::from(club.level),
            }),
            text,
            ts: event_time_ms.unwrap_or(event.timestamp),
            source: Source::Native,
        })
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Command {
    pub kind: CommandKind,
    pub value: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CommandKind {
    Song,
    Blindbox,
}

impl CommandKind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Song => "song",
            Self::Blindbox => "blindbox",
        }
    }
}

pub fn parse_command(text: &str) -> Option<Command> {
    let normalized = text.split_whitespace().collect::<Vec<_>>().join(" ");
    if normalized.is_empty() {
        return None;
    }

    if let Some(inner) = normalized.strip_prefix("排队") {
        if let Some(middle) = inner.strip_suffix("盲盒") {
            let value = middle.trim();
            if !value.is_empty() {
                return Some(Command {
                    kind: CommandKind::Blindbox,
                    value: clip(value),
                });
            }
        }
    }

    if let Some(rest) = normalized.strip_prefix("排队") {
        let value = rest.trim();
        if !value.is_empty() && value != "盲盒" {
            return Some(Command {
                kind: CommandKind::Song,
                value: clip(value),
            });
        }
    }

    if normalized.starts_with('排') && !normalized.starts_with("排队") {
        let value = normalized.trim_start_matches('排').trim();
        if !value.is_empty() {
            return Some(Command {
                kind: CommandKind::Song,
                value: clip(value),
            });
        }
    }
    None
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AnchorSettings {
    pub room_id: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RouterSettings {
    #[serde(default)]
    pub anchor: Option<AnchorSettings>,
    #[serde(default = "default_auto_approve_level")]
    pub auto_approve_level: i64,
    #[serde(default)]
    pub queue_max: usize,
    #[serde(default = "default_true")]
    pub auto_approve_enabled: bool,
    #[serde(default)]
    pub auto_approve_fan_club_only: bool,
    #[serde(default)]
    pub per_user_queue_max: usize,
    #[serde(default)]
    pub duplicate_policy: DuplicatePolicy,
}

impl Default for RouterSettings {
    fn default() -> Self {
        Self {
            anchor: None,
            auto_approve_level: 5,
            queue_max: 0,
            auto_approve_enabled: true,
            auto_approve_fan_club_only: false,
            per_user_queue_max: 0,
            duplicate_policy: DuplicatePolicy::Allow,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum DuplicatePolicy {
    #[default]
    Allow,
    Reject,
    Notify,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct QueueEntry {
    #[serde(default)]
    pub item_id: String,
    #[serde(default)]
    pub nick: String,
    #[serde(default)]
    pub kind: Option<CommandKind>,
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub value: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct PendingRequest {
    #[serde(default)]
    pub request_id: String,
    #[serde(default)]
    pub nick: String,
    #[serde(default)]
    pub kind: Option<CommandKind>,
    #[serde(default)]
    pub value: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct RouterState {
    #[serde(default)]
    pub queue: Vec<QueueEntry>,
    #[serde(default)]
    pub pending: Vec<PendingRequest>,
    #[serde(default)]
    pub locked: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Decision {
    Auto,
    Pending,
    Ignored,
    Duplicate,
    RoomNotAllowed,
    Locked,
    PerUserCap,
    DuplicateSong,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RequestPayload {
    pub request_id: String,
    pub nick: String,
    pub badge: Option<Badge>,
    pub kind: CommandKind,
    pub value: String,
    pub source: Source,
    pub ts: i64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub full: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub dup: Option<bool>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RouterEvent {
    #[serde(rename = "type")]
    pub event_type: String,
    pub p: RequestPayload,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RouteResult {
    pub decision: Decision,
    pub events: Vec<RouterEvent>,
}

pub struct DanmakuRouter {
    seen: VecDeque<(String, i64)>,
    request_sequence: u64,
}

impl Default for DanmakuRouter {
    fn default() -> Self {
        Self::new()
    }
}

impl DanmakuRouter {
    pub fn new() -> Self {
        Self {
            seen: VecDeque::new(),
            request_sequence: 0,
        }
    }

    pub fn route(
        &mut self,
        input: NormalizedDanmaku,
        settings: &RouterSettings,
        state: &RouterState,
        now_ms: i64,
    ) -> RouteResult {
        if let Some(anchor) = &settings.anchor {
            if !anchor.room_id.is_empty()
                && !input.room_id.is_empty()
                && input.room_id != anchor.room_id
            {
                return result(Decision::RoomNotAllowed);
            }
        }
        if state.locked {
            return result(Decision::Locked);
        }
        let Some(command) = parse_command(&input.text) else {
            return result(Decision::Ignored);
        };

        let key = format!(
            "{}\0{}:{}",
            input.nick,
            command.kind.as_str(),
            command.value
        );
        if self.is_recent_duplicate(&key, now_ms) {
            return result(Decision::Duplicate);
        }
        self.remember(key, now_ms);

        let nick = truncate_js(&input.nick, 40);
        let all = state
            .queue
            .iter()
            .map(|entry| entry.nick.as_str())
            .chain(state.pending.iter().map(|entry| entry.nick.as_str()));
        if settings.per_user_queue_max > 0
            && !nick.is_empty()
            && all.filter(|candidate| *candidate == nick).count() >= settings.per_user_queue_max
        {
            return result(Decision::PerUserCap);
        }

        let mut dup = false;
        if settings.duplicate_policy != DuplicatePolicy::Allow && command.kind == CommandKind::Song
        {
            let mine = normalize_song(&command.value);
            let duplicate = !mine.is_empty()
                && (state.queue.iter().any(|entry| {
                    let kind = entry.kind.unwrap_or(CommandKind::Song);
                    let candidate = if entry.title.is_empty() {
                        &entry.value
                    } else {
                        &entry.title
                    };
                    kind == CommandKind::Song && normalize_song(candidate) == mine
                }) || state.pending.iter().any(|entry| {
                    let kind = entry.kind.unwrap_or(CommandKind::Song);
                    kind == CommandKind::Song && normalize_song(&entry.value) == mine
                }));
            if duplicate && settings.duplicate_policy == DuplicatePolicy::Reject {
                return result(Decision::DuplicateSong);
            }
            dup = duplicate;
        }

        let request_id = self.next_request_id(now_ms);
        let threshold = settings.auto_approve_level;
        let fan_only = settings.auto_approve_fan_club_only;
        let auto = settings.auto_approve_enabled
            && input.badge.as_ref().is_some_and(|badge| {
                threshold < 999 && badge.level >= threshold && (!fan_only || badge.level > 0)
            });
        let base = RequestPayload {
            request_id,
            nick,
            badge: input.badge,
            kind: command.kind,
            value: command.value,
            source: input.source,
            ts: input.ts,
            full: None,
            dup: dup.then_some(true),
        };
        if auto {
            return RouteResult {
                decision: Decision::Auto,
                events: vec![RouterEvent {
                    event_type: "request_auto".to_string(),
                    p: base,
                }],
            };
        }
        let full = settings.queue_max > 0 && state.queue.len() >= settings.queue_max;
        RouteResult {
            decision: Decision::Pending,
            events: vec![RouterEvent {
                event_type: "request_in".to_string(),
                p: RequestPayload {
                    full: Some(full),
                    ..base
                },
            }],
        }
    }

    fn is_recent_duplicate(&mut self, key: &str, now_ms: i64) -> bool {
        self.seen
            .iter()
            .rev()
            .find(|(candidate, _)| candidate == key)
            .is_some_and(|(_, previous)| now_ms - previous < 3_000)
    }

    fn remember(&mut self, key: String, now_ms: i64) {
        self.seen.push_back((key, now_ms));
        while self.seen.len() > 200 {
            self.seen.pop_front();
        }
    }

    fn next_request_id(&mut self, now_ms: i64) -> String {
        let sequence = self.request_sequence;
        self.request_sequence = self.request_sequence.wrapping_add(1);
        format!("r{now_ms:x}{sequence:x}")
    }
}

fn result(decision: Decision) -> RouteResult {
    RouteResult {
        decision,
        events: Vec::new(),
    }
}

fn clip(value: &str) -> String {
    truncate_js(value.trim(), 40)
}

/// Mirrors JavaScript `String.prototype.slice(0, limit)` in UTF-16 code units.
pub fn truncate_js(value: &str, limit: usize) -> String {
    let mut units = 0;
    let mut output = String::new();
    for character in value.chars() {
        let width = character.len_utf16();
        if units + width > limit {
            break;
        }
        units += width;
        output.push(character);
    }
    output
}

pub fn strip_emoji_placeholders(text: &str) -> String {
    let mut output = String::with_capacity(text.len());
    let mut remaining = text;

    while let Some(relative_start) = remaining.find('[') {
        output.push_str(&remaining[..relative_start]);
        let after_open = &remaining[relative_start + 1..];
        let mut utf16_units = 0;
        let mut closing_index = None;

        for (index, character) in after_open.char_indices() {
            if character == ']' {
                if (1..=12).contains(&utf16_units) {
                    closing_index = Some(index);
                }
                break;
            }
            utf16_units += character.len_utf16();
            if utf16_units > 12 {
                break;
            }
        }

        if let Some(closing_index) = closing_index {
            remaining = &after_open[closing_index + 1..];
        } else {
            output.push('[');
            remaining = after_open;
        }
    }
    output.push_str(remaining);
    output
}

fn normalize_song(value: &str) -> String {
    value
        .chars()
        .flat_map(char::to_lowercase)
        .filter(|character| {
            !character.is_whitespace() && !"·・,，.。!！?？'\"“”‘’()（）-—_~～".contains(*character)
        })
        .collect()
}

fn default_auto_approve_level() -> i64 {
    5
}

fn default_true() -> bool {
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    fn settings() -> RouterSettings {
        RouterSettings {
            anchor: Some(AnchorSettings {
                room_id: "100000000000001".to_string(),
            }),
            ..Default::default()
        }
    }

    fn input(nick: &str, text: &str, level: Option<i64>) -> NormalizedDanmaku {
        NormalizedDanmaku {
            room_id: "100000000000001".to_string(),
            nick: nick.to_string(),
            badge: level.map(|level| Badge {
                name: "团".to_string(),
                level,
            }),
            text: text.to_string(),
            ts: 1,
            source: Source::Dyhub,
        }
    }

    #[test]
    fn parses_original_command_examples() {
        assert_eq!(
            parse_command("排队 晴天"),
            Some(Command {
                kind: CommandKind::Song,
                value: "晴天".to_string()
            })
        );
        assert_eq!(
            parse_command("排  晴天 "),
            Some(Command {
                kind: CommandKind::Song,
                value: "晴天".to_string()
            })
        );
        assert_eq!(
            parse_command("排队 流行伤感 盲盒"),
            Some(Command {
                kind: CommandKind::Blindbox,
                value: "流行伤感".to_string()
            })
        );
        assert_eq!(parse_command("排队 盲盒"), None);
        assert_eq!(parse_command("今天天气不错"), None);
        assert_eq!(parse_command(""), None);
    }

    #[test]
    fn native_chat_event_maps_to_existing_router_contract() {
        let event = EventEnvelope {
            id: "event-1".to_string(),
            room_id: "100000000000001".to_string(),
            timestamp: 2_000,
            received_at: 2_001,
            kind: EventKind::Chat {
                user: crate::events::User {
                    id: "user-1".to_string(),
                    short_id: Some("42".to_string()),
                    nickname: "完整昵称".to_string(),
                    avatar: None,
                    sec_uid: None,
                    pay_level: 8,
                    fans_club: Some(crate::events::FansClub {
                        name: "澪星羽".to_string(),
                        level: 10,
                        status: 1,
                        anchor_id: "anchor-1".to_string(),
                    }),
                    badges: Vec::new(),
                },
                content: "排队 [比心] 晴天".to_string(),
                sticker: false,
                emoji_id: None,
                event_time_ms: Some(1_999),
            },
        };
        let input = NormalizedDanmaku::from_event(&event).unwrap();
        assert_eq!(input.source, Source::Native);
        assert_eq!(input.nick, "完整昵称");
        assert_eq!(input.badge.as_ref().map(|badge| badge.level), Some(10));
        assert_eq!(input.ts, 1_999);
        assert_eq!(parse_command(&input.text).unwrap().value, "晴天");
    }

    #[test]
    fn soft_priority_and_threshold() {
        let mut router = DanmakuRouter::new();
        let auto = router.route(
            input("A", "排队 晴天", Some(9)),
            &settings(),
            &RouterState::default(),
            1_000,
        );
        assert_eq!(auto.decision, Decision::Auto);
        assert_eq!(auto.events[0].event_type, "request_auto");
        assert_eq!(auto.events[0].p.value, "晴天");

        let pending = router.route(
            input("B", "排 听海", Some(3)),
            &settings(),
            &RouterState::default(),
            2_000,
        );
        assert_eq!(pending.decision, Decision::Pending);
        assert_eq!(pending.events[0].event_type, "request_in");
        assert_eq!(pending.events[0].p.badge.as_ref().unwrap().level, 3);

        let disabled = router.route(
            input("D", "排队 稻香", Some(2)),
            &RouterSettings {
                auto_approve_level: 999,
                ..settings()
            },
            &RouterState::default(),
            4_000,
        );
        assert_eq!(disabled.decision, Decision::Pending);
    }

    #[test]
    fn queue_full_locked_and_room_constraints() {
        let mut router = DanmakuRouter::new();
        let state = RouterState {
            queue: vec![QueueEntry::default(), QueueEntry::default()],
            ..Default::default()
        };
        let full = router.route(
            input("A", "排队 X", None),
            &RouterSettings {
                queue_max: 2,
                ..settings()
            },
            &state,
            1_000,
        );
        assert_eq!(full.decision, Decision::Pending);
        assert_eq!(full.events[0].p.full, Some(true));

        let mut wrong_room = input("A", "排队 X", None);
        wrong_room.room_id = "100000000002".to_string();
        assert_eq!(
            router
                .route(wrong_room, &settings(), &RouterState::default(), 2_000)
                .decision,
            Decision::RoomNotAllowed
        );
        assert_eq!(
            router
                .route(
                    input("A", "排队 X", None),
                    &settings(),
                    &RouterState {
                        locked: true,
                        ..Default::default()
                    },
                    3_000
                )
                .decision,
            Decision::Locked
        );
    }

    #[test]
    fn dedupe_matches_three_second_window() {
        let mut router = DanmakuRouter::new();
        assert_eq!(
            router
                .route(
                    input("A", "排队 晴天", None),
                    &settings(),
                    &RouterState::default(),
                    1_000
                )
                .decision,
            Decision::Pending
        );
        assert_eq!(
            router
                .route(
                    input("A", "排队 晴天", None),
                    &settings(),
                    &RouterState::default(),
                    2_500
                )
                .decision,
            Decision::Duplicate
        );
        assert_eq!(
            router
                .route(
                    input("A", "排队 晴天", None),
                    &settings(),
                    &RouterState::default(),
                    4_200
                )
                .decision,
            Decision::Pending
        );
    }

    #[test]
    fn newer_prop07_rules_are_preserved() {
        let mut router = DanmakuRouter::new();
        let disabled = RouterSettings {
            auto_approve_enabled: false,
            ..settings()
        };
        assert_eq!(
            router
                .route(
                    input("A", "排队 晴天", Some(10)),
                    &disabled,
                    &RouterState::default(),
                    1
                )
                .decision,
            Decision::Pending
        );
        let fan_only = RouterSettings {
            auto_approve_level: 1,
            auto_approve_fan_club_only: true,
            ..settings()
        };
        assert_eq!(
            router
                .route(
                    input("B", "排队 稻香", None),
                    &fan_only,
                    &RouterState::default(),
                    2
                )
                .decision,
            Decision::Pending
        );
        assert_eq!(
            router
                .route(
                    input("C", "排队 稻香", Some(3)),
                    &fan_only,
                    &RouterState::default(),
                    3
                )
                .decision,
            Decision::Auto
        );
    }

    #[test]
    fn per_user_and_duplicate_song_policies() {
        let state = RouterState {
            queue: vec![QueueEntry {
                nick: "A".to_string(),
                kind: Some(CommandKind::Song),
                title: "晴天".to_string(),
                ..Default::default()
            }],
            pending: vec![PendingRequest {
                nick: "A".to_string(),
                kind: Some(CommandKind::Song),
                value: "稻香".to_string(),
                ..Default::default()
            }],
            locked: false,
        };
        let mut router = DanmakuRouter::new();
        assert_eq!(
            router
                .route(
                    input("A", "排队 夜曲", Some(20)),
                    &RouterSettings {
                        per_user_queue_max: 2,
                        ..settings()
                    },
                    &state,
                    1
                )
                .decision,
            Decision::PerUserCap
        );
        assert_eq!(
            router
                .route(
                    input("B", "排队 晴 天！", None),
                    &RouterSettings {
                        duplicate_policy: DuplicatePolicy::Reject,
                        ..settings()
                    },
                    &state,
                    2
                )
                .decision,
            Decision::DuplicateSong
        );
        let notify = router.route(
            input("C", "排队 晴天", None),
            &RouterSettings {
                duplicate_policy: DuplicatePolicy::Notify,
                ..settings()
            },
            &state,
            3,
        );
        assert_eq!(notify.decision, Decision::Pending);
        assert_eq!(notify.events[0].p.dup, Some(true));
    }

    #[test]
    fn badge_name_is_not_truncated_by_router() {
        let long_name = "星".repeat(60);
        let mut item = input("A", "排队 晴天", Some(9));
        item.badge.as_mut().unwrap().name = long_name.clone();
        let routed = DanmakuRouter::new().route(item, &settings(), &RouterState::default(), 1);
        assert_eq!(routed.events[0].p.badge.as_ref().unwrap().name, long_name);
    }
}
