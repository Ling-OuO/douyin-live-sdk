pub use crate::command::strip_emoji_placeholders;
use crate::command::{
    truncate_js, Badge, DanmakuRouter, Decision, NormalizedDanmaku, RouterEvent, RouterSettings,
    RouterState, Source,
};
use axum::body::Bytes;
use axum::extract::{DefaultBodyLimit, Request, State};
use axum::http::header::{
    ACCESS_CONTROL_ALLOW_HEADERS, ACCESS_CONTROL_ALLOW_METHODS, ACCESS_CONTROL_ALLOW_ORIGIN,
    CONTENT_TYPE,
};
use axum::http::{HeaderMap, HeaderValue, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use hmac::{Hmac, Mac};
use serde::Serialize;
use serde_json::Value;
use sha2::Sha256;
use std::sync::{Arc, Mutex, MutexGuard};
use subtle::ConstantTimeEq;
use tokio::net::TcpListener;
use tokio::time::{timeout, Duration};

type HmacSha256 = Hmac<Sha256>;

const MAX_NICK_UTF16: usize = 40;
const MAX_WEBHOOK_BODY_BYTES: usize = 2 * 1024 * 1024;
const WEBHOOK_BODY_TIMEOUT: Duration = Duration::from_secs(5);

#[derive(Clone, Default)]
pub struct WebhookConfig {
    pub dyhub_secret: Option<String>,
    pub default_room_id: Option<String>,
    pub settings: RouterSettings,
    pub state: RouterState,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct SourceTimestamps {
    pub userscript: Option<i64>,
    pub dyhub: Option<i64>,
    pub native: Option<i64>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct WebhookStats {
    pub last_event_at: Option<i64>,
    pub last_danmaku_at: SourceTimestamps,
    pub dedup_dropped: u64,
    pub accepted: u64,
    pub ignored: u64,
    pub auto: u64,
    pub pending: u64,
    pub duplicate: u64,
    pub room_blocked: u64,
    pub locked: u64,
    pub per_user_cap: u64,
    pub duplicate_song: u64,
    pub invalid_json: u64,
    pub bad_signature: u64,
    pub last_decision: Option<Decision>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct WebhookResponse {
    pub ok: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ignored: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub decision: Option<Decision>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub events: Vec<RouterEvent>,
}

impl WebhookResponse {
    fn error(error: &'static str) -> Self {
        Self {
            ok: false,
            error: Some(error.to_string()),
            ignored: None,
            decision: None,
            events: Vec::new(),
        }
    }

    fn ignored() -> Self {
        Self {
            ok: true,
            error: None,
            ignored: Some(true),
            decision: None,
            events: Vec::new(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HealthResponse {
    pub ok: bool,
    pub service: &'static str,
    pub hmac_configured: bool,
    pub room_id: Option<String>,
    #[serde(flatten)]
    pub danmaku: WebhookStats,
}

pub struct WebhookEngine {
    router: DanmakuRouter,
    settings: RouterSettings,
    router_state: RouterState,
    dyhub_secret: Option<String>,
    default_room_id: Option<String>,
    stats: WebhookStats,
}

impl WebhookEngine {
    pub fn new(config: WebhookConfig) -> Self {
        let mut settings = config.settings;
        let default_room_id = config.default_room_id.filter(|room_id| !room_id.is_empty());
        if settings.anchor.is_none() {
            if let Some(room_id) = &default_room_id {
                settings.anchor = Some(crate::command::AnchorSettings {
                    room_id: room_id.clone(),
                });
            }
        }
        Self {
            router: DanmakuRouter::new(),
            settings,
            router_state: config.state,
            dyhub_secret: config.dyhub_secret.filter(|secret| !secret.is_empty()),
            default_room_id,
            stats: WebhookStats::default(),
        }
    }

    pub fn settings(&self) -> &RouterSettings {
        &self.settings
    }

    pub fn set_settings(&mut self, settings: RouterSettings) {
        self.settings = settings;
    }

    pub fn router_state(&self) -> &RouterState {
        &self.router_state
    }

    pub fn set_router_state(&mut self, state: RouterState) {
        self.router_state = state;
    }

    pub fn stats(&self) -> &WebhookStats {
        &self.stats
    }

    pub fn health(&self) -> HealthResponse {
        HealthResponse {
            ok: true,
            service: "douyin-live-sdk-webhook",
            hmac_configured: self.dyhub_secret.is_some(),
            room_id: self
                .settings
                .anchor
                .as_ref()
                .map(|anchor| anchor.room_id.clone())
                .or_else(|| self.default_room_id.clone()),
            danmaku: self.stats.clone(),
        }
    }

    pub fn process_raw(
        &mut self,
        raw_body: &[u8],
        signature: Option<&str>,
        now_ms: i64,
    ) -> WebhookResponse {
        let value: Value = match serde_json::from_slice(raw_body) {
            Ok(value) => value,
            Err(_) => {
                self.stats.invalid_json = self.stats.invalid_json.saturating_add(1);
                return WebhookResponse::error("invalid-json");
            }
        };

        let source = webhook_source(&value);
        match source {
            Source::Userscript => self.stats.last_danmaku_at.userscript = Some(now_ms),
            Source::Dyhub => self.stats.last_danmaku_at.dyhub = Some(now_ms),
            Source::Native => self.stats.last_danmaku_at.native = Some(now_ms),
        }

        if source == Source::Dyhub
            && !verify_dyhub_signature(raw_body, signature, self.dyhub_secret.as_deref())
        {
            self.stats.bad_signature = self.stats.bad_signature.saturating_add(1);
            return WebhookResponse::error("bad-signature");
        }

        let Some(mut input) = (match source {
            Source::Userscript => validate_userscript(&value, now_ms),
            Source::Dyhub => validate_dyhub(&value, now_ms),
            Source::Native => None,
        }) else {
            self.stats.ignored = self.stats.ignored.saturating_add(1);
            return WebhookResponse::ignored();
        };
        if input.room_id.is_empty() {
            input.room_id = self.default_room_id.clone().unwrap_or_default();
        }

        let route = self
            .router
            .route(input, &self.settings, &self.router_state, now_ms);
        self.stats.last_decision = Some(route.decision);
        match route.decision {
            Decision::Auto => self.stats.auto = self.stats.auto.saturating_add(1),
            Decision::Pending => self.stats.pending = self.stats.pending.saturating_add(1),
            Decision::Ignored => self.stats.ignored = self.stats.ignored.saturating_add(1),
            Decision::Duplicate => {
                self.stats.duplicate = self.stats.duplicate.saturating_add(1);
                self.stats.dedup_dropped = self.stats.dedup_dropped.saturating_add(1);
            }
            Decision::RoomNotAllowed => {
                self.stats.room_blocked = self.stats.room_blocked.saturating_add(1);
            }
            Decision::Locked => self.stats.locked = self.stats.locked.saturating_add(1),
            Decision::PerUserCap => {
                self.stats.per_user_cap = self.stats.per_user_cap.saturating_add(1);
            }
            Decision::DuplicateSong => {
                self.stats.duplicate_song = self.stats.duplicate_song.saturating_add(1);
            }
        }
        if !route.events.is_empty() {
            self.stats.accepted = self.stats.accepted.saturating_add(1);
            self.stats.last_event_at = Some(now_ms);
        }

        WebhookResponse {
            ok: true,
            error: None,
            ignored: None,
            decision: Some(route.decision),
            events: route.events,
        }
    }
}

#[derive(Clone)]
pub struct WebhookState {
    engine: Arc<Mutex<WebhookEngine>>,
}

impl WebhookState {
    pub fn new(config: WebhookConfig) -> Self {
        Self {
            engine: Arc::new(Mutex::new(WebhookEngine::new(config))),
        }
    }

    pub fn process(
        &self,
        raw_body: &[u8],
        signature: Option<&str>,
        now_ms: i64,
    ) -> WebhookResponse {
        self.engine().process_raw(raw_body, signature, now_ms)
    }

    pub fn set_settings(&self, settings: RouterSettings) {
        self.engine().set_settings(settings);
    }

    pub fn set_router_state(&self, state: RouterState) {
        self.engine().set_router_state(state);
    }

    pub fn health(&self) -> HealthResponse {
        self.engine().health()
    }

    fn engine(&self) -> MutexGuard<'_, WebhookEngine> {
        self.engine
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }
}

impl Default for WebhookState {
    fn default() -> Self {
        Self::new(WebhookConfig::default())
    }
}

pub fn webhook_source(value: &Value) -> Source {
    if value.get("source").and_then(Value::as_str) == Some("userscript") {
        Source::Userscript
    } else {
        Source::Dyhub
    }
}

pub fn verify_dyhub_signature(
    raw_body: &[u8],
    signature: Option<&str>,
    secret: Option<&str>,
) -> bool {
    let Some(secret) = secret.filter(|secret| !secret.is_empty()) else {
        return true;
    };
    let Some(signature) = signature else {
        return false;
    };
    let bytes = signature.as_bytes();
    if bytes.len() != 71 || !bytes[..7].eq_ignore_ascii_case(b"sha256=") {
        return false;
    }
    let Ok(provided) = hex::decode(&bytes[7..]) else {
        return false;
    };
    if provided.len() != 32 {
        return false;
    }

    let Ok(mut mac) = HmacSha256::new_from_slice(secret.as_bytes()) else {
        return false;
    };
    mac.update(raw_body);
    let expected = mac.finalize().into_bytes();
    bool::from(expected.as_slice().ct_eq(provided.as_slice()))
}

pub fn validate_dyhub(value: &Value, now_ms: i64) -> Option<NormalizedDanmaku> {
    if value.get("type").and_then(Value::as_str) != Some("chat") {
        return None;
    }
    let content = js_string(value.pointer("/data/content"));
    let text = strip_emoji_placeholders(&content).trim().to_string();
    if text.is_empty() {
        return None;
    }

    Some(NormalizedDanmaku {
        room_id: truthy_room_id(value.get("roomId")),
        nick: truncate_js(&js_string(value.pointer("/user/nickname")), MAX_NICK_UTF16),
        badge: fans_club_badge(value.pointer("/user/fansClub")),
        text,
        ts: timestamp(value.get("ts"), now_ms),
        source: Source::Dyhub,
    })
}

pub fn validate_userscript(value: &Value, now_ms: i64) -> Option<NormalizedDanmaku> {
    if value.get("source").and_then(Value::as_str) != Some("userscript") {
        return None;
    }
    let text = js_string(value.get("text")).trim().to_string();
    if text.is_empty() {
        return None;
    }
    let badge_value = value.get("badge")?;
    let badge = fans_club_badge(Some(badge_value));

    Some(NormalizedDanmaku {
        room_id: truthy_room_id(value.get("roomId")),
        nick: truncate_js(&js_string(value.get("nick")), MAX_NICK_UTF16),
        badge,
        text,
        ts: timestamp(value.get("ts"), now_ms),
        source: Source::Userscript,
    })
}

fn fans_club_badge(value: Option<&Value>) -> Option<Badge> {
    let fans_club = value?.as_object()?;
    let level = parse_js_number(fans_club.get("level")?)?;
    if !level.is_finite() || level < i64::MIN as f64 || level > i64::MAX as f64 {
        return None;
    }
    Some(Badge {
        name: js_string(fans_club.get("name")),
        level: level.trunc() as i64,
    })
}

fn timestamp(value: Option<&Value>, now_ms: i64) -> i64 {
    let parsed = value.and_then(parse_js_number).unwrap_or(0.0);
    if parsed.is_finite() && parsed != 0.0 && parsed >= i64::MIN as f64 && parsed <= i64::MAX as f64
    {
        parsed.trunc() as i64
    } else {
        now_ms
    }
}

fn parse_js_number(value: &Value) -> Option<f64> {
    match value {
        Value::Null => Some(0.0),
        Value::Bool(value) => Some(if *value { 1.0 } else { 0.0 }),
        Value::Number(number) => number.as_f64().filter(|value| value.is_finite()),
        Value::String(value) => {
            let trimmed = value.trim();
            if trimmed.is_empty() {
                Some(0.0)
            } else {
                trimmed
                    .parse::<f64>()
                    .ok()
                    .filter(|value| value.is_finite())
            }
        }
        Value::Array(_) | Value::Object(_) => None,
    }
}

fn js_string(value: Option<&Value>) -> String {
    match value {
        None | Some(Value::Null) => String::new(),
        Some(Value::String(value)) => value.clone(),
        Some(Value::Number(value)) => value.to_string(),
        Some(Value::Bool(value)) => value.to_string(),
        Some(Value::Array(values)) => values
            .iter()
            .map(|value| js_string(Some(value)))
            .collect::<Vec<_>>()
            .join(","),
        Some(Value::Object(_)) => "[object Object]".to_string(),
    }
}

fn truthy_room_id(value: Option<&Value>) -> String {
    let Some(value) = value else {
        return String::new();
    };
    let truthy = match value {
        Value::Null => false,
        Value::Bool(value) => *value,
        Value::Number(value) => value.as_f64().is_some_and(|value| value != 0.0),
        Value::String(value) => !value.is_empty(),
        Value::Array(_) | Value::Object(_) => true,
    };
    if truthy {
        js_string(Some(value))
    } else {
        String::new()
    }
}

pub fn router(state: WebhookState) -> Router {
    Router::new()
        .route("/health", get(health).options(cors_preflight))
        .route("/ingest/danmaku", post(ingest).options(cors_preflight))
        .layer(DefaultBodyLimit::max(MAX_WEBHOOK_BODY_BYTES))
        .with_state(state)
}

pub async fn serve(listener: TcpListener, state: WebhookState) -> std::io::Result<()> {
    axum::serve(listener, router(state)).await
}

async fn ingest(
    State(state): State<WebhookState>,
    headers: HeaderMap,
    request: Request,
) -> Response {
    let body: Bytes = match timeout(
        WEBHOOK_BODY_TIMEOUT,
        axum::body::to_bytes(request.into_body(), MAX_WEBHOOK_BODY_BYTES),
    )
    .await
    {
        Ok(Ok(body)) => body,
        Ok(Err(_)) => {
            return json_response(
                StatusCode::PAYLOAD_TOO_LARGE,
                &WebhookResponse::error("request-too-large"),
            );
        }
        Err(_) => {
            return json_response(
                StatusCode::REQUEST_TIMEOUT,
                &WebhookResponse::error("request-timeout"),
            );
        }
    };
    let signature = headers
        .get("x-dyhub-signature")
        .and_then(|value| value.to_str().ok());
    let response = state.process(&body, signature, unix_time_ms());
    json_response(StatusCode::OK, &response)
}

async fn health(State(state): State<WebhookState>) -> Response {
    json_response(StatusCode::OK, &state.health())
}

async fn cors_preflight() -> Response {
    let mut response = StatusCode::NO_CONTENT.into_response();
    add_cors_headers(response.headers_mut());
    response
}

fn json_response<T: Serialize>(status: StatusCode, value: &T) -> Response {
    let mut response = (status, Json(value)).into_response();
    response.headers_mut().insert(
        CONTENT_TYPE,
        HeaderValue::from_static("application/json; charset=utf-8"),
    );
    add_cors_headers(response.headers_mut());
    response
}

fn add_cors_headers(headers: &mut HeaderMap) {
    headers.insert(ACCESS_CONTROL_ALLOW_ORIGIN, HeaderValue::from_static("*"));
    headers.insert(
        ACCESS_CONTROL_ALLOW_METHODS,
        HeaderValue::from_static("GET, POST, OPTIONS"),
    );
    headers.insert(
        ACCESS_CONTROL_ALLOW_HEADERS,
        HeaderValue::from_static("content-type, x-dyhub-signature"),
    );
}

fn unix_time_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |duration| {
            i64::try_from(duration.as_millis()).unwrap_or(i64::MAX)
        })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::command::{AnchorSettings, DuplicatePolicy};
    use serde_json::json;

    fn sign(raw: &[u8], secret: &str) -> String {
        let mut mac = HmacSha256::new_from_slice(secret.as_bytes()).unwrap();
        mac.update(raw);
        format!("sha256={}", hex::encode(mac.finalize().into_bytes()))
    }

    fn engine() -> WebhookEngine {
        WebhookEngine::new(WebhookConfig {
            dyhub_secret: Some("s3cret".to_string()),
            default_room_id: Some("100000000000001".to_string()),
            settings: RouterSettings {
                anchor: Some(AnchorSettings {
                    room_id: "100000000000001".to_string(),
                }),
                ..Default::default()
            },
            ..Default::default()
        })
    }

    #[test]
    fn hmac_accepts_exact_raw_body_and_rejects_tampering() {
        let raw = r#"{"type":"chat","data":{"content":"排队 晴天"}}"#.as_bytes();
        let signature = sign(raw, "s3cret");
        assert!(verify_dyhub_signature(
            raw,
            Some(&signature),
            Some("s3cret")
        ));
        assert!(verify_dyhub_signature(
            raw,
            Some(&signature.to_uppercase().replacen("SHA256=", "sha256=", 1)),
            Some("s3cret")
        ));
        assert!(!verify_dyhub_signature(
            raw,
            Some(&signature),
            Some("different")
        ));
        assert!(!verify_dyhub_signature(
            b"{}",
            Some(&signature),
            Some("s3cret")
        ));
        assert!(!verify_dyhub_signature(
            raw,
            Some("sha256=00"),
            Some("s3cret")
        ));
        assert!(!verify_dyhub_signature(raw, None, Some("s3cret")));
        assert!(verify_dyhub_signature(raw, None, None));
        assert!(verify_dyhub_signature(raw, None, Some("")));
    }

    #[test]
    fn dyhub_mapping_matches_original_contract() {
        let event = json!({
            "type": "chat",
            "roomId": 100000000000001_u64,
            "ts": "1798378000000",
            "user": {
                "nickname": "小A",
                "fansClub": { "name": "", "level": "12", "status": 1 }
            },
            "data": { "content": "排队 晴天[比心]" }
        });
        let input = validate_dyhub(&event, 42).unwrap();
        assert_eq!(input.room_id, "100000000000001");
        assert_eq!(input.nick, "小A");
        assert_eq!(input.text, "排队 晴天");
        assert_eq!(input.ts, 1_798_378_000_000);
        assert_eq!(input.badge.unwrap().level, 12);
        assert_eq!(input.source, Source::Dyhub);

        assert!(validate_dyhub(
            &json!({"type": "gift", "user": {"nickname": "x"}, "data": {}}),
            42
        )
        .is_none());
        assert!(validate_dyhub(
            &json!({"type": "chat", "user": {"nickname": "x"}, "data": {"content": "[比心]"}}),
            42
        )
        .is_none());
    }

    #[test]
    fn emoji_placeholder_removal_matches_bounded_utf16_rule() {
        assert_eq!(
            strip_emoji_placeholders("A[比心]B[666]C[]D[123456789012]E[1234567890123]F"),
            "ABC[]DE[1234567890123]F"
        );
        let thirteen_utf16 = format!("[{}]", "😀".repeat(6) + "a");
        assert_eq!(strip_emoji_placeholders(&thirteen_utf16), thirteen_utf16);
        let twelve_utf16 = format!("[{}]", "😀".repeat(6));
        assert_eq!(strip_emoji_placeholders(&twelve_utf16), "");
    }

    #[test]
    fn userscript_requires_explicit_badge_field_and_numeric_string_level() {
        let missing = json!({
            "source": "userscript", "nick": "A", "text": "排队 X", "ts": 1
        });
        assert!(validate_userscript(&missing, 42).is_none());

        let explicit_null = json!({
            "source": "userscript", "nick": "A", "text": "排队 X",
            "ts": 1, "badge": null
        });
        assert!(validate_userscript(&explicit_null, 42)
            .unwrap()
            .badge
            .is_none());

        let with_badge = json!({
            "source": "userscript", "nick": "A", "text": "排队 X",
            "ts": 1, "badge": {"name": "星光", "level": "8"}
        });
        assert_eq!(
            validate_userscript(&with_badge, 42)
                .unwrap()
                .badge
                .unwrap()
                .level,
            8
        );
    }

    #[test]
    fn signed_chat_routes_and_bad_signature_does_not_consume_dedupe() {
        let mut engine = engine();
        let event = json!({
            "type": "chat",
            "roomId": "100000000000001",
            "ts": 1798378000000_i64,
            "user": {"nickname": "小A", "fansClub": {"name": "", "level": 12}},
            "data": {"content": "排队 晴天[比心]"}
        });
        let raw = serde_json::to_vec(&event).unwrap();
        let signature = sign(&raw, "s3cret");

        let rejected = engine.process_raw(&raw, Some("sha256=00"), 1_000);
        assert_eq!(rejected.error.as_deref(), Some("bad-signature"));
        assert_eq!(engine.stats().bad_signature, 1);

        let accepted = engine.process_raw(&raw, Some(&signature), 1_000);
        assert!(accepted.ok);
        assert_eq!(accepted.decision, Some(Decision::Auto));
        assert_eq!(accepted.events[0].event_type, "request_auto");
        assert_eq!(accepted.events[0].p.value, "晴天");
        assert_eq!(accepted.events[0].p.badge.as_ref().unwrap().level, 12);
        assert_eq!(engine.stats().accepted, 1);
        assert_eq!(engine.stats().auto, 1);

        let duplicate = engine.process_raw(&raw, Some(&signature), 2_000);
        assert_eq!(duplicate.decision, Some(Decision::Duplicate));
        assert!(duplicate.events.is_empty());
        assert_eq!(engine.stats().dedup_dropped, 1);
        assert_eq!(engine.stats().duplicate, 1);
    }

    #[test]
    fn invalid_json_and_non_chat_use_original_compatible_response_shapes() {
        let mut engine = engine();
        let invalid = engine.process_raw(b"{", None, 1_000);
        assert!(!invalid.ok);
        assert_eq!(invalid.error.as_deref(), Some("invalid-json"));
        assert_eq!(
            serde_json::to_value(&invalid).unwrap(),
            json!({"ok": false, "error": "invalid-json"})
        );

        let raw = br#"{"type":"gift","user":{"nickname":"x"},"data":{}}"#;
        let signature = sign(raw, "s3cret");
        let ignored = engine.process_raw(raw, Some(&signature), 1_000);
        assert_eq!(
            serde_json::to_value(&ignored).unwrap(),
            json!({"ok": true, "ignored": true})
        );
        assert_eq!(engine.stats().ignored, 1);
    }

    #[test]
    fn settings_room_lock_per_user_and_duplicate_policy_are_enforced() {
        let mut engine = WebhookEngine::new(WebhookConfig {
            default_room_id: Some("room-1".to_string()),
            settings: RouterSettings {
                anchor: Some(AnchorSettings {
                    room_id: "room-1".to_string(),
                }),
                per_user_queue_max: 1,
                duplicate_policy: DuplicatePolicy::Reject,
                ..Default::default()
            },
            state: RouterState {
                queue: vec![crate::command::QueueEntry {
                    nick: "A".to_string(),
                    kind: Some(crate::command::CommandKind::Song),
                    title: "晴天".to_string(),
                    ..Default::default()
                }],
                ..Default::default()
            },
            ..Default::default()
        });
        let wrong_room = json!({
            "source": "userscript", "roomId": "room-2", "nick": "B",
            "badge": null, "text": "排队 听海", "ts": 1
        });
        assert_eq!(
            engine
                .process_raw(&serde_json::to_vec(&wrong_room).unwrap(), None, 1)
                .decision,
            Some(Decision::RoomNotAllowed)
        );
        let duplicate_song = json!({
            "source": "userscript", "roomId": "room-1", "nick": "B",
            "badge": null, "text": "排队 晴 天！", "ts": 1
        });
        assert_eq!(
            engine
                .process_raw(&serde_json::to_vec(&duplicate_song).unwrap(), None, 2)
                .decision,
            Some(Decision::DuplicateSong)
        );
        let per_user = json!({
            "source": "userscript", "roomId": "room-1", "nick": "A",
            "badge": null, "text": "排队 夜曲", "ts": 1
        });
        assert_eq!(
            engine
                .process_raw(&serde_json::to_vec(&per_user).unwrap(), None, 3)
                .decision,
            Some(Decision::PerUserCap)
        );
    }

    #[test]
    fn health_reports_room_configuration_without_secret() {
        let state = WebhookState::new(WebhookConfig {
            dyhub_secret: Some("do-not-expose".to_string()),
            default_room_id: Some("room-1".to_string()),
            ..Default::default()
        });
        let value = serde_json::to_value(state.health()).unwrap();
        assert_eq!(value["hmacConfigured"], true);
        assert_eq!(value["roomId"], "room-1");
        assert!(!value.to_string().contains("do-not-expose"));
    }
}
