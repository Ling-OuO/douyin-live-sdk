use crate::events::LiveStatus;
use async_trait::async_trait;
use regex::Regex;
use reqwest::{Client, Url};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::sync::OnceLock;
use std::time::Duration;
use thiserror::Error;

#[derive(Debug, Error)]
pub enum RoomError {
    #[error("invalid room reference: {0}")]
    InvalidReference(String),
    #[error("room request failed: {0}")]
    Transport(String),
    #[error("room endpoint returned HTTP {0}")]
    HttpStatus(u16),
    #[error("room response was invalid: {0}")]
    InvalidResponse(String),
    #[error("room status is unavailable: {0}")]
    StatusUnavailable(String),
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RoomReference {
    pub web_rid: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub source_url: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RoomResolved {
    pub web_rid: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub room_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub owner_uid: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub anchor_name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    pub status: LiveStatus,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub raw_status_code: Option<i64>,
    pub status_field: String,
    pub observed_at_ms: i64,
}

pub fn parse_room_reference(input: &str) -> Result<RoomReference, RoomError> {
    let input = input.trim();
    if input.is_empty() {
        return Err(RoomError::InvalidReference("empty input".to_string()));
    }

    if input.chars().all(|character| character.is_ascii_digit()) {
        return Ok(RoomReference {
            web_rid: input.to_string(),
            source_url: None,
        });
    }

    let url = Url::parse(input).map_err(|error| RoomError::InvalidReference(error.to_string()))?;
    if !matches!(
        url.host_str(),
        Some("live.douyin.com") | Some("www.douyin.com")
    ) {
        return Err(RoomError::InvalidReference(format!(
            "unsupported host: {}",
            url.host_str().unwrap_or("unknown")
        )));
    }
    let segments = url
        .path_segments()
        .map(|segments| segments.filter(|part| !part.is_empty()).collect::<Vec<_>>())
        .unwrap_or_default();
    let web_rid = segments
        .last()
        .copied()
        .filter(|part| part.chars().all(|character| character.is_ascii_digit()))
        .ok_or_else(|| RoomError::InvalidReference("URL has no numeric room id".to_string()))?;
    Ok(RoomReference {
        web_rid: web_rid.to_string(),
        source_url: Some(url.to_string()),
    })
}

#[async_trait]
pub trait RoomResolver: Send + Sync {
    async fn resolve(&self, reference: &RoomReference) -> Result<RoomResolved, RoomError>;
}

#[derive(Debug, Clone)]
pub struct HttpRoomResolver {
    client: Client,
    enter_endpoint: String,
    homepage: String,
    timeout: Duration,
    proxy: Option<String>,
}

impl HttpRoomResolver {
    pub fn new() -> Result<Self, RoomError> {
        let timeout = Duration::from_secs(12);
        let client = Client::builder()
            .no_proxy()
            .timeout(timeout)
            .cookie_store(true)
            .user_agent(
                "Mozilla/5.0 (Windows NT 10.0; Win64; x64) \
                 AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36",
            )
            .build()
            .map_err(|error| RoomError::Transport(error.to_string()))?;
        Ok(Self {
            client,
            enter_endpoint: "https://live.douyin.com/webcast/room/web/enter/".to_string(),
            homepage: "https://live.douyin.com/".to_string(),
            timeout,
            proxy: None,
        })
    }

    pub fn with_endpoints(
        homepage: impl Into<String>,
        enter_endpoint: impl Into<String>,
    ) -> Result<Self, RoomError> {
        let mut resolver = Self::new()?;
        resolver.homepage = homepage.into();
        resolver.enter_endpoint = enter_endpoint.into();
        Ok(resolver)
    }

    pub fn with_proxy(mut self, proxy: impl Into<String>) -> Result<Self, RoomError> {
        let proxy = proxy.into();
        let proxy = if proxy.contains("://") {
            proxy
        } else {
            format!("http://{proxy}")
        };
        self.client = Client::builder()
            .proxy(
                reqwest::Proxy::all(&proxy)
                    .map_err(|error| RoomError::Transport(error.to_string()))?,
            )
            .timeout(self.timeout)
            .cookie_store(true)
            .user_agent(
                "Mozilla/5.0 (Windows NT 10.0; Win64; x64) \
                 AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36",
            )
            .build()
            .map_err(|error| RoomError::Transport(error.to_string()))?;
        self.proxy = Some(proxy);
        Ok(self)
    }

    pub fn proxy(&self) -> Option<&str> {
        self.proxy.as_deref()
    }
}

impl Default for HttpRoomResolver {
    fn default() -> Self {
        Self::new().expect("default reqwest client should build")
    }
}

#[async_trait]
impl RoomResolver for HttpRoomResolver {
    async fn resolve(&self, reference: &RoomReference) -> Result<RoomResolved, RoomError> {
        // Warm the cookie jar so the enter endpoint receives a ttwid when the
        // service issues one. Failure here is non-fatal; enter may still work.
        if !self.homepage.is_empty() {
            let _ = self.client.get(&self.homepage).send().await;
        }

        let mut url = Url::parse(&self.enter_endpoint)
            .map_err(|error| RoomError::Transport(error.to_string()))?;
        url.query_pairs_mut()
            .append_pair("aid", "6383")
            .append_pair("app_name", "douyin_web")
            .append_pair("live_id", "1")
            .append_pair("device_platform", "web")
            .append_pair("language", "zh-CN")
            .append_pair("enter_from", "web_live")
            .append_pair("cookie_enabled", "true")
            .append_pair("screen_width", "1920")
            .append_pair("screen_height", "1080")
            .append_pair("browser_language", "zh-CN")
            .append_pair("browser_platform", "Win32")
            .append_pair("browser_name", "Chrome")
            .append_pair("browser_version", "131.0.0.0")
            .append_pair("web_rid", &reference.web_rid);

        let response = self
            .client
            .get(url)
            .header(
                "Referer",
                format!("https://live.douyin.com/{}", reference.web_rid),
            )
            .timeout(self.timeout)
            .send()
            .await
            .map_err(|error| RoomError::Transport(error.to_string()))?;
        let status = response.status();
        if !status.is_success() {
            return Err(RoomError::HttpStatus(status.as_u16()));
        }
        let body = response
            .bytes()
            .await
            .map_err(|error| RoomError::Transport(error.to_string()))?;
        let observed_at_ms = now_ms();
        parse_enter_response(&reference.web_rid, &body, observed_at_ms)
    }
}

pub fn parse_enter_response(
    web_rid: &str,
    body: &[u8],
    observed_at_ms: i64,
) -> Result<RoomResolved, RoomError> {
    let value: Value = serde_json::from_slice(body)
        .map_err(|error| RoomError::InvalidResponse(error.to_string()))?;
    let data = value
        .get("data")
        .filter(|data| !data.is_null())
        .ok_or_else(|| RoomError::InvalidResponse("missing data object".to_string()))?;
    let room = data
        .get("data")
        .and_then(Value::as_array)
        .and_then(|rooms| rooms.first())
        .ok_or_else(|| RoomError::StatusUnavailable("no room object in data.data".to_string()))?;
    let user = data.get("user");

    let room_id = string_field(room.get("id_str"));
    let owner_uid = string_field(user.and_then(|user| user.get("id_str")));
    let anchor_name = string_field(user.and_then(|user| user.get("nickname")));
    let title = string_field(room.get("title"));

    let room_status = room.get("status").and_then(Value::as_i64);
    let top_status = data.get("room_status").and_then(Value::as_i64);

    let (status, raw_status_code, status_field) = if let Some(code) = room_status {
        (map_room_status(code), Some(code), "room.status".to_string())
    } else if let Some(code) = top_status {
        // Reports disagree about `room_status` (0/2 semantics). Keep the raw
        // value and refuse to invent a Live/Ended decision from it.
        (
            LiveStatus::Unknown,
            Some(code),
            "room_status(conflicting semantics; not classified)".to_string(),
        )
    } else {
        (
            LiveStatus::Unknown,
            None,
            "status field missing".to_string(),
        )
    };

    Ok(RoomResolved {
        web_rid: web_rid.to_string(),
        room_id,
        owner_uid,
        anchor_name,
        title,
        status,
        raw_status_code,
        status_field,
        observed_at_ms,
    })
}

/// Parses the minimal room metadata embedded in the public live page. This is a
/// best-effort fallback for diagnostics; it is deliberately not used as a
/// definitive liveness signal when the status field is missing.
pub fn parse_room_html(html: &str) -> Option<(Option<String>, Option<i64>)> {
    static ROOM_RE: OnceLock<Regex> = OnceLock::new();
    let regex = ROOM_RE.get_or_init(|| {
        Regex::new(r#""roomId"\s*:\s*"?(?P<id>\d+)"?.*?"status"\s*:\s*(?P<status>\d+)"#)
            .expect("valid room regex")
    });
    let captures = regex.captures(html)?;
    let id = captures.name("id").map(|value| value.as_str().to_string());
    let status = captures
        .name("status")
        .and_then(|value| value.as_str().parse::<i64>().ok());
    Some((id, status))
}

pub fn map_room_status(code: i64) -> LiveStatus {
    match code {
        2 => LiveStatus::Live,
        4 => LiveStatus::Ended,
        _ => LiveStatus::Unknown,
    }
}

fn string_field(value: Option<&Value>) -> Option<String> {
    let value = value?;
    if let Some(text) = value.as_str() {
        return (!text.is_empty()).then(|| text.to_string());
    }
    value.as_i64().map(|number| number.to_string())
}

fn now_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|duration| duration.as_millis() as i64)
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_numeric_and_url_room_references() {
        assert_eq!(parse_room_reference("12345").unwrap().web_rid, "12345");
        assert_eq!(
            parse_room_reference("https://live.douyin.com/12345?x=1")
                .unwrap()
                .web_rid,
            "12345"
        );
        assert!(parse_room_reference("https://example.com/123").is_err());
    }

    #[test]
    fn maps_known_room_statuses_and_keeps_unknown_explicit() {
        assert_eq!(map_room_status(2), LiveStatus::Live);
        assert_eq!(map_room_status(4), LiveStatus::Ended);
        assert_eq!(map_room_status(3), LiveStatus::Unknown);
    }

    #[test]
    fn enter_response_extracts_room_fields() {
        let body = r#"{
            "data": {
                "data": [{"id_str":"7001","title":"测试直播","status":2}],
                "user": {"id_str":"9001","nickname":"主播"}
            }
        }"#
        .as_bytes();
        let room = parse_enter_response("12345", body, 42).unwrap();
        assert_eq!(room.web_rid, "12345");
        assert_eq!(room.room_id.as_deref(), Some("7001"));
        assert_eq!(room.owner_uid.as_deref(), Some("9001"));
        assert_eq!(room.status, LiveStatus::Live);
        assert_eq!(room.status_field, "room.status");
    }

    #[test]
    fn conflicting_top_level_room_status_is_not_guessed() {
        let body = br#"{"data":{"data":[{"id_str":"1"}],"room_status":0}}"#;
        let room = parse_enter_response("123", body, 42).unwrap();
        assert_eq!(room.status, LiveStatus::Unknown);
        assert_eq!(room.raw_status_code, Some(0));
    }
}
