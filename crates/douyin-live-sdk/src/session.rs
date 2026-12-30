use crate::credentials::Credentials;
use crate::dedupe::{DedupConfig, EventDeduplicator};
use crate::events::{EventEnvelope, EventKind, LiveStatus};
use crate::metrics::{MetricsSnapshot, SessionMetrics};
use crate::queue::BoundedEventQueue;
use crate::reconnect::ReconnectPolicy;
use crate::signing::{Signature, SigningProvider, SigningRequest};
use douyin_live_proto::{
    decode_frame, decode_message_payload, encode_ack, encode_heartbeat, DecodedFrame,
    DecoderConfig, ProtocolError, RawEvent,
};
use futures_util::{SinkExt, StreamExt};
use reqwest::header::{HeaderName, HeaderValue};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use thiserror::Error;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;
use tokio::sync::watch;
use tokio::time::{sleep_until, Instant};
use tokio_tungstenite::tungstenite::client::IntoClientRequest;
use tokio_tungstenite::tungstenite::handshake::client::{Request, Response};
use tokio_tungstenite::tungstenite::Message;
use url::Url;

pub const DEFAULT_WS_ENDPOINTS: &[&str] = &[
    "wss://webcast100-ws-web-lq.douyin.com/webcast/im/push/v2/",
    "wss://webcast3-ws-web-lq.douyin.com/webcast/im/push/v2/",
    "wss://webcast5-ws-web-lf.douyin.com/webcast/im/push/v2/",
    "wss://webcast5-ws-web-hl.douyin.com/webcast/im/push/v2/",
    "wss://webcast3-ws-web-hl.douyin.com/webcast/im/push/v2/",
    "wss://webcast3-ws-web-lf.douyin.com/webcast/im/push/v2/",
];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum HeartbeatMode {
    Binary,
    WebSocketPing,
}

#[derive(Clone)]
pub struct SessionConfig {
    pub room_id: String,
    pub user_unique_id: String,
    pub credentials: Credentials,
    pub ws_endpoints: Vec<String>,
    pub signing: Arc<dyn SigningProvider>,
    pub decoder: DecoderConfig,
    pub reconnect: ReconnectPolicy,
    pub dedupe: DedupConfig,
    pub queue_capacity: usize,
    pub connect_timeout: Duration,
    pub idle_timeout: Duration,
    pub heartbeat_interval: Duration,
    pub heartbeat_mode: HeartbeatMode,
    pub query_overrides: BTreeMap<String, String>,
    pub auto_reconnect: bool,
    pub http_proxy: Option<String>,
}

impl std::fmt::Debug for SessionConfig {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("SessionConfig")
            .field("room_id", &self.room_id)
            .field("user_unique_id", &self.user_unique_id)
            .field("credentials", &self.credentials)
            .field("ws_endpoint_count", &self.ws_endpoints.len())
            .field("signing", &self.signing.name())
            .field("decoder", &self.decoder)
            .field("reconnect", &self.reconnect)
            .field("dedupe", &self.dedupe)
            .field("queue_capacity", &self.queue_capacity)
            .field("connect_timeout", &self.connect_timeout)
            .field("idle_timeout", &self.idle_timeout)
            .field("heartbeat_interval", &self.heartbeat_interval)
            .field("heartbeat_mode", &self.heartbeat_mode)
            .field(
                "query_override_names",
                &self.query_overrides.keys().collect::<Vec<_>>(),
            )
            .field("auto_reconnect", &self.auto_reconnect)
            .field(
                "http_proxy",
                &self.http_proxy.as_ref().map(|_| "<configured>"),
            )
            .finish()
    }
}

impl SessionConfig {
    pub fn new(
        room_id: impl Into<String>,
        user_unique_id: impl Into<String>,
        signing: Arc<dyn SigningProvider>,
    ) -> Self {
        Self {
            room_id: room_id.into(),
            user_unique_id: user_unique_id.into(),
            credentials: Credentials::default(),
            ws_endpoints: DEFAULT_WS_ENDPOINTS
                .iter()
                .map(|endpoint| (*endpoint).to_string())
                .collect(),
            signing,
            decoder: DecoderConfig::default(),
            reconnect: ReconnectPolicy::default(),
            dedupe: DedupConfig::default(),
            queue_capacity: 1_024,
            connect_timeout: Duration::from_secs(12),
            idle_timeout: Duration::from_secs(90),
            heartbeat_interval: Duration::from_secs(10),
            heartbeat_mode: HeartbeatMode::Binary,
            query_overrides: BTreeMap::new(),
            auto_reconnect: true,
            http_proxy: None,
        }
    }

    pub fn with_http_proxy(mut self, proxy: impl Into<String>) -> Self {
        let proxy = proxy.into();
        self.http_proxy = (!proxy.trim().is_empty()).then_some(proxy);
        self
    }
}

#[derive(Debug, Error)]
pub enum SessionError {
    #[error("no WebSocket endpoint configured")]
    NoEndpoints,
    #[error("invalid WebSocket URL: {0}")]
    InvalidUrl(String),
    #[error("invalid request header {name}: {reason}")]
    InvalidHeader { name: String, reason: String },
    #[error("signing failed")]
    Signing(#[from] crate::signing::SigningError),
    #[error("event queue is closed")]
    QueueClosed,
    #[error("WebSocket error: {0}")]
    WebSocket(String),
    #[error("protocol error: {0}")]
    Protocol(#[from] ProtocolError),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RunOutcome {
    Ended,
    Stopped,
    Exhausted,
    QueueClosed,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SessionReport {
    pub outcome: RunOutcome,
    pub metrics: MetricsSnapshot,
}

impl Serialize for RunOutcome {
    fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: serde::Serializer,
    {
        serializer.serialize_str(match self {
            Self::Ended => "ended",
            Self::Stopped => "stopped",
            Self::Exhausted => "exhausted",
            Self::QueueClosed => "queue_closed",
        })
    }
}

pub fn default_query(room_id: &str, user_unique_id: &str) -> BTreeMap<String, String> {
    let mut params = BTreeMap::new();
    for (key, value) in [
        ("app_name", "douyin_web"),
        ("version_code", "180800"),
        ("webcast_sdk_version", "1.0.14-beta.0"),
        ("update_version_code", "1.0.14-beta.0"),
        ("compress", "gzip"),
        ("device_platform", "web"),
        ("cookie_enabled", "true"),
        ("screen_width", "1536"),
        ("screen_height", "864"),
        ("browser_language", "zh-CN"),
        ("browser_platform", "Win32"),
        ("browser_name", "Chrome"),
        ("browser_version", "131.0.0.0"),
        ("browser_online", "true"),
        ("tz_name", "Asia/Shanghai"),
        ("host", "https://live.douyin.com"),
        ("aid", "6383"),
        ("live_id", "1"),
        ("did_rule", "3"),
        ("endpoint", "live_pc"),
        ("support_wrds", "1"),
        ("user_unique_id", user_unique_id),
        ("im_path", "/webcast/im/fetch/"),
        ("identity", "audience"),
        ("need_persist_msg_count", "15"),
        ("room_id", room_id),
        ("heartbeatDuration", "0"),
    ] {
        params.insert(key.to_string(), value.to_string());
    }
    params
}

pub fn build_ws_url(
    endpoint: &str,
    config: &SessionConfig,
    cursor: &str,
    internal_ext: &str,
    signature: &Signature,
) -> Result<Url, SessionError> {
    let mut url =
        Url::parse(endpoint).map_err(|error| SessionError::InvalidUrl(error.to_string()))?;
    let now = now_ms();
    let cursor = if cursor.is_empty() {
        format!("d-1_u-1_fh-7392091211001140287_t-{now}_r-1")
    } else {
        cursor.to_string()
    };
    let internal_ext = if internal_ext.is_empty() {
        format!(
            "internal_src:dim|wss_push_room_id:{}|wss_push_did:{}|first_req_ms:{}|fetch_time:{now}|seq:1|wss_info:0-{now}-0-0|wrds_v:7392094459690748497",
            config.room_id,
            config.user_unique_id,
            now.saturating_sub(100)
        )
    } else {
        internal_ext.to_string()
    };

    let mut params = default_query(&config.room_id, &config.user_unique_id);
    params.extend(config.query_overrides.clone());
    params.insert("cursor".to_string(), cursor);
    params.insert("internal_ext".to_string(), internal_ext);
    params.extend(signature.query_params.clone());

    {
        let mut pairs = url.query_pairs_mut();
        for (key, value) in params {
            pairs.append_pair(&key, &value);
        }
    }
    Ok(url)
}

pub struct Session {
    config: SessionConfig,
    metrics: Arc<SessionMetrics>,
    queue: BoundedEventQueue,
    next_event_sequence: AtomicU64,
}

impl Session {
    pub fn new(config: SessionConfig) -> (Self, crate::queue::EventReceiver) {
        let (queue, receiver) = BoundedEventQueue::channel(config.queue_capacity);
        let metrics = Arc::new(SessionMetrics::new());
        (
            Self {
                config,
                metrics: metrics.clone(),
                queue: queue.clone(),
                next_event_sequence: AtomicU64::new(0),
            },
            receiver,
        )
    }

    pub fn metrics(&self) -> Arc<SessionMetrics> {
        self.metrics.clone()
    }

    pub async fn run(
        &self,
        mut stop: watch::Receiver<bool>,
    ) -> Result<SessionReport, SessionError> {
        let queue = self.queue.clone();
        let mut dedupe = EventDeduplicator::new(self.config.dedupe.clone());
        let mut cursor = String::new();
        let mut internal_ext = String::new();
        let mut current_status = LiveStatus::Connecting;
        let mut reconnect_attempt = 0_u32;
        let mut endpoint_index = 0_usize;

        self.emit_status(
            &queue,
            &mut current_status,
            LiveStatus::Connecting,
            "initial connect",
        )?;

        loop {
            if *stop.borrow() {
                self.emit_status(
                    &queue,
                    &mut current_status,
                    LiveStatus::Stopped,
                    "stop requested",
                )?;
                return Ok(self.report(RunOutcome::Stopped));
            }
            if self.config.ws_endpoints.is_empty() {
                return Err(SessionError::NoEndpoints);
            }
            let endpoint =
                &self.config.ws_endpoints[endpoint_index % self.config.ws_endpoints.len()];
            let signed = self
                .config
                .signing
                .sign(&SigningRequest {
                    room_id: self.config.room_id.clone(),
                    user_unique_id: self.config.user_unique_id.clone(),
                    timestamp_ms: now_ms(),
                    cursor: cursor.clone(),
                    internal_ext: internal_ext.clone(),
                })
                .await?;
            let url = build_ws_url(endpoint, &self.config, &cursor, &internal_ext, &signed)?;
            let request = self.build_request(url, &signed)?;

            let connect_result = tokio::select! {
                result = tokio::time::timeout(
                    self.config.connect_timeout,
                    self.connect_request(request),
                ) => result,
                changed = stop.changed() => {
                    if changed.is_err() || *stop.borrow() {
                        self.emit_status(&queue, &mut current_status, LiveStatus::Stopped, "stop requested")?;
                        return Ok(self.report(RunOutcome::Stopped));
                    }
                    continue;
                }
            };

            let stream = match connect_result {
                Ok(Ok((stream, _response))) => {
                    self.emit_status(
                        &queue,
                        &mut current_status,
                        LiveStatus::Live,
                        "websocket connected",
                    )?;
                    stream
                }
                Ok(Err(error)) => {
                    self.emit_status(
                        &queue,
                        &mut current_status,
                        LiveStatus::Error,
                        format!("connect failed: {}", classify_session_connect_error(&error)),
                    )?;
                    if !self
                        .schedule_reconnect(
                            &queue,
                            &mut current_status,
                            &mut reconnect_attempt,
                            &mut endpoint_index,
                            &mut stop,
                        )
                        .await?
                    {
                        return Ok(self.report(if *stop.borrow() {
                            RunOutcome::Stopped
                        } else {
                            RunOutcome::Exhausted
                        }));
                    }
                    continue;
                }
                Err(_) => {
                    self.emit_status(
                        &queue,
                        &mut current_status,
                        LiveStatus::Error,
                        "connect timed out",
                    )?;
                    if !self
                        .schedule_reconnect(
                            &queue,
                            &mut current_status,
                            &mut reconnect_attempt,
                            &mut endpoint_index,
                            &mut stop,
                        )
                        .await?
                    {
                        return Ok(self.report(if *stop.borrow() {
                            RunOutcome::Stopped
                        } else {
                            RunOutcome::Exhausted
                        }));
                    }
                    continue;
                }
            };

            let connection_started = Instant::now();
            let outcome = self
                .run_connection(
                    stream,
                    &queue,
                    &mut dedupe,
                    &mut cursor,
                    &mut internal_ext,
                    &mut stop,
                )
                .await?;
            match outcome {
                ConnectionOutcome::Ended => {
                    self.emit_status(
                        &queue,
                        &mut current_status,
                        LiveStatus::Ended,
                        "control message status=3",
                    )?;
                    return Ok(self.report(RunOutcome::Ended));
                }
                ConnectionOutcome::Stopped => {
                    self.emit_status(
                        &queue,
                        &mut current_status,
                        LiveStatus::Stopped,
                        "stop requested",
                    )?;
                    return Ok(self.report(RunOutcome::Stopped));
                }
                ConnectionOutcome::Disconnected(reason) => {
                    if connection_started.elapsed() >= self.config.reconnect.stable_reset_after {
                        reconnect_attempt = 0;
                    }
                    if !self.config.auto_reconnect {
                        self.emit_status(&queue, &mut current_status, LiveStatus::Error, reason)?;
                        return Ok(self.report(RunOutcome::Exhausted));
                    }
                    self.emit_status(
                        &queue,
                        &mut current_status,
                        LiveStatus::Reconnecting,
                        reason,
                    )?;
                    if !self
                        .wait_reconnect(
                            &queue,
                            &mut current_status,
                            &mut reconnect_attempt,
                            &mut stop,
                        )
                        .await?
                    {
                        return Ok(self.report(if *stop.borrow() {
                            RunOutcome::Stopped
                        } else {
                            RunOutcome::Exhausted
                        }));
                    }
                    endpoint_index = endpoint_index.wrapping_add(1);
                }
            }
        }
    }

    async fn connect_request(
        &self,
        request: Request,
    ) -> Result<
        (
            tokio_tungstenite::WebSocketStream<tokio_tungstenite::MaybeTlsStream<TcpStream>>,
            Response,
        ),
        SessionError,
    > {
        let Some(proxy) = self.config.http_proxy.as_deref() else {
            return tokio_tungstenite::connect_async(request)
                .await
                .map_err(handshake_error);
        };

        let target = request.uri().clone();
        let host = target
            .host()
            .ok_or_else(|| SessionError::InvalidUrl("WebSocket URL has no host".to_string()))?;
        let port = target
            .port_u16()
            .or_else(|| (target.scheme_str() == Some("wss")).then_some(443))
            .or_else(|| (target.scheme_str() == Some("ws")).then_some(80))
            .ok_or_else(|| SessionError::InvalidUrl("WebSocket URL has no port".to_string()))?;
        let proxy = normalize_proxy_url(proxy)?;
        let proxy_url =
            Url::parse(&proxy).map_err(|error| SessionError::InvalidUrl(error.to_string()))?;
        let proxy_host = proxy_url
            .host_str()
            .ok_or_else(|| SessionError::InvalidUrl("HTTP proxy has no host".to_string()))?;
        let proxy_port = proxy_url.port_or_known_default().unwrap_or(80);
        let mut socket = TcpStream::connect((proxy_host, proxy_port))
            .await
            .map_err(|error| SessionError::WebSocket(format!("proxy connect failed: {error}")))?;

        let mut connect = format!(
            "CONNECT {host}:{port} HTTP/1.1\r\nHost: {host}:{port}\r\nProxy-Connection: Keep-Alive\r\n"
        );
        connect.push_str("\r\n");
        socket
            .write_all(connect.as_bytes())
            .await
            .map_err(|error| {
                SessionError::WebSocket(format!("proxy CONNECT write failed: {error}"))
            })?;

        let mut response = Vec::with_capacity(512);
        let mut byte = [0_u8; 1];
        while response.len() < 16 * 1024 {
            let read = socket.read(&mut byte).await.map_err(|error| {
                SessionError::WebSocket(format!("proxy CONNECT read failed: {error}"))
            })?;
            if read == 0 {
                break;
            }
            response.push(byte[0]);
            if response.ends_with(b"\r\n\r\n") {
                break;
            }
        }
        let header = String::from_utf8_lossy(&response);
        let status = header
            .lines()
            .next()
            .and_then(|line| line.split_whitespace().nth(1))
            .and_then(|value| value.parse::<u16>().ok());
        if status != Some(200) {
            return Err(SessionError::WebSocket(format!(
                "proxy CONNECT rejected: {}",
                status.unwrap_or_default()
            )));
        }

        tokio_tungstenite::client_async_tls_with_config(request, socket, None, None)
            .await
            .map_err(handshake_error)
    }

    fn build_request(
        &self,
        url: Url,
        signed: &Signature,
    ) -> Result<tokio_tungstenite::tungstenite::handshake::client::Request, SessionError> {
        let mut request = url
            .as_str()
            .into_client_request()
            .map_err(handshake_error)?;
        let headers = request.headers_mut();
        if let Some(cookie) = self.config.credentials.cookie_header() {
            insert_header(headers, "cookie", &cookie)?;
        }
        if let Some(user_agent) = &self.config.credentials.user_agent {
            insert_header(headers, "user-agent", user_agent)?;
        }
        if let Some(origin) = &self.config.credentials.origin {
            insert_header(headers, "origin", origin)?;
        }
        if let Some(referer) = &self.config.credentials.referer {
            insert_header(headers, "referer", referer)?;
        }
        for (name, value) in &signed.headers {
            insert_header(headers, name, value)?;
        }
        Ok(request)
    }

    async fn run_connection(
        &self,
        stream: tokio_tungstenite::WebSocketStream<
            tokio_tungstenite::MaybeTlsStream<tokio::net::TcpStream>,
        >,
        queue: &BoundedEventQueue,
        dedupe: &mut EventDeduplicator,
        cursor: &mut String,
        internal_ext: &mut String,
        stop: &mut watch::Receiver<bool>,
    ) -> Result<ConnectionOutcome, SessionError> {
        let (mut writer, mut reader) = stream.split();
        let mut heartbeat = tokio::time::interval(
            self.config
                .heartbeat_interval
                .max(Duration::from_millis(100)),
        );
        heartbeat.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
        heartbeat.tick().await;
        let mut last_activity = Instant::now();
        let mut heartbeat_warned = false;

        loop {
            let idle_deadline = last_activity + self.config.idle_timeout;
            tokio::select! {
                biased;
                changed = stop.changed() => {
                    if changed.is_err() || *stop.borrow() {
                        return Ok(ConnectionOutcome::Stopped);
                    }
                }
                _ = sleep_until(idle_deadline) => {
                    return Ok(ConnectionOutcome::Disconnected("idle timeout".to_string()));
                }
                _ = heartbeat.tick() => {
                    if !heartbeat_warned {
                        heartbeat_warned = true;
                        if matches!(self.config.signing.name(), "none") {
                            tracing::warn!("session uses no signing provider; real platform connections will likely be rejected");
                        }
                    }
                    let frame = encode_heartbeat();
                    let message = match self.config.heartbeat_mode {
                        HeartbeatMode::Binary => Message::Binary(frame),
                        HeartbeatMode::WebSocketPing => Message::Ping(frame),
                    };
                    if let Err(error) = writer.send(message).await {
                        return Ok(ConnectionOutcome::Disconnected(format!("heartbeat send failed: {error}")));
                    }
                    self.metrics.heartbeats_sent.fetch_add(1, Ordering::Relaxed);
                    // Only inbound traffic proves that the remote endpoint is still alive.
                }
                incoming = reader.next() => {
                    let Some(incoming) = incoming else {
                        return Ok(ConnectionOutcome::Disconnected("websocket closed".to_string()));
                    };
                    let message = match incoming {
                        Ok(message) => message,
                        Err(error) => return Ok(ConnectionOutcome::Disconnected(format!("websocket read failed: {error}"))),
                    };
                    last_activity = Instant::now();
                    match message {
                        Message::Binary(bytes) => {
                            self.metrics.frames_received.fetch_add(1, Ordering::Relaxed);
                            self.metrics.bytes_received.fetch_add(bytes.len() as u64, Ordering::Relaxed);
                            match decode_frame(&bytes, &self.config.decoder) {
                                Ok(DecodedFrame::Heartbeat | DecodedFrame::Ack { .. }) => {}
                                Ok(DecodedFrame::Unknown { .. }) => {}
                                Ok(DecodedFrame::Response { frame, response, .. }) => {
                                    if !response.cursor.is_empty() {
                                        *cursor = response.cursor.clone();
                                    }
                                    if !response.internal_ext.is_empty() {
                                        *internal_ext = response.internal_ext.clone();
                                    }
                                    if response.need_ack {
                                        let ack = encode_ack(frame.log_id, &response.internal_ext);
                                        if let Err(error) = writer.send(Message::Binary(ack)).await {
                                            return Ok(ConnectionOutcome::Disconnected(format!("ack send failed: {error}")));
                                        }
                                        self.metrics.acks_sent.fetch_add(1, Ordering::Relaxed);
                                    }
                                    for message in response.messages_list {
                                        self.metrics.messages.fetch_add(1, Ordering::Relaxed);
                                        match decode_message_payload(&message.method, &message.payload) {
                                            Ok(raw) => {
                                                if self.handle_raw_event(
                                                    queue,
                                                    dedupe,
                                                    &message.method,
                                                    message.msg_id,
                                                    raw,
                                                )? {
                                                    return Ok(ConnectionOutcome::Ended);
                                                }
                                            }
                                            Err(error) => {
                                                self.metrics.malformed_messages.fetch_add(1, Ordering::Relaxed);
                                                self.emit(
                                                    queue,
                                                    EventKind::ProtocolError {
                                                        method: message.method.clone(),
                                                        error: error.to_string(),
                                                    },
                                                )?;
                                            }
                                        }
                                    }
                                }
                                Err(error) => {
                                    self.metrics.frames_rejected.fetch_add(1, Ordering::Relaxed);
                                    tracing::warn!(%error, "rejected protocol frame");
                                    self.emit(
                                        queue,
                                        EventKind::ProtocolError {
                                            method: "frame".to_string(),
                                            error: error.to_string(),
                                        },
                                    )?;
                                }
                            }
                        }
                        Message::Ping(payload) => {
                            self.metrics.ws_pings_received.fetch_add(1, Ordering::Relaxed);
                            if let Err(error) = writer.send(Message::Pong(payload)).await {
                                return Ok(ConnectionOutcome::Disconnected(format!("pong send failed: {error}")));
                            }
                        }
                        Message::Pong(_) => {}
                        Message::Close(frame) => {
                            return Ok(ConnectionOutcome::Disconnected(format!("close frame: {frame:?}")));
                        }
                        Message::Text(_) | Message::Frame(_) => {}
                    }
                }
            }
        }
    }

    /// Returns true only when the server sent the end-of-stream control.
    fn handle_raw_event(
        &self,
        queue: &BoundedEventQueue,
        dedupe: &mut EventDeduplicator,
        method: &str,
        msg_id: i64,
        raw: RawEvent,
    ) -> Result<bool, SessionError> {
        // Control messages must always take effect. Periodic state updates with
        // no ID must not collapse into a single empty deduplication key.
        let key = match &raw {
            RawEvent::Control { .. } | RawEvent::Unknown { .. } => None,
            _ if msg_id != 0 => Some(format!("{}:{method}:{msg_id}", self.config.room_id)),
            RawEvent::Chat { user, content, .. }
            | RawEvent::EmojiChat {
                user,
                default_content: content,
                ..
            }
            | RawEvent::FansClub { user, content, .. } => Some(format!(
                "{}:{method}:no-id:{}:{}:{content}",
                self.config.room_id,
                user.id.len(),
                user.id
            )),
            _ => None,
        };
        if key.is_some_and(|key| dedupe.check_and_insert(key, now_ms())) {
            self.metrics.dedup_dropped.fetch_add(1, Ordering::Relaxed);
            return Ok(false);
        }

        let (counter, event) = match raw {
            RawEvent::Chat {
                user,
                content,
                event_time,
                ..
            } => (
                &self.metrics.chats,
                EventKind::Chat {
                    user: user.into(),
                    content,
                    sticker: false,
                    emoji_id: None,
                    event_time_ms: normalize_event_time(event_time),
                },
            ),
            RawEvent::EmojiChat {
                user,
                emoji_id,
                default_content,
            } => (
                &self.metrics.chats,
                EventKind::Chat {
                    user: user.into(),
                    content: default_content,
                    sticker: true,
                    emoji_id: Some(emoji_id),
                    event_time_ms: None,
                },
            ),
            RawEvent::FansClub {
                user,
                event_type,
                content,
            } => (
                &self.metrics.fans_club,
                EventKind::FansClub {
                    user: user.into(),
                    event_type,
                    content,
                },
            ),
            RawEvent::Control { status } => return Ok(status == 3),
            RawEvent::Member { user, details } => (
                &self.metrics.members,
                EventKind::Member {
                    user: user.into(),
                    details,
                },
            ),
            RawEvent::Banner(data) => (&self.metrics.banners, EventKind::Banner(data)),
            RawEvent::RoomStats(stats) => (&self.metrics.room_stats, EventKind::RoomStats(stats)),
            RawEvent::RoomUserSeq(seq) => {
                (&self.metrics.room_user_seq, EventKind::RoomUserSeq(seq))
            }
            RawEvent::RanklistHourEntrance(info) => (
                &self.metrics.ranklist_hour_entrances,
                EventKind::RanklistHourEntrance(info),
            ),
            RawEvent::RoomRank { ranks } => (
                &self.metrics.room_ranks,
                EventKind::RoomRank {
                    ranks: ranks
                        .into_iter()
                        .map(|rank| crate::events::RankEntry {
                            user: rank.user.map(Into::into),
                            score_str: rank.score_str,
                            profile_hidden: rank.profile_hidden,
                        })
                        .collect(),
                },
            ),
            RawEvent::Like {
                user,
                count,
                total,
                scene,
            } => (
                &self.metrics.likes,
                EventKind::Like {
                    user: user.map(Into::into),
                    count,
                    total,
                    scene,
                },
            ),
            RawEvent::Social {
                user,
                share_type,
                action,
                share_target,
                follow_count,
            } => (
                &self.metrics.social,
                EventKind::Social {
                    user: user.map(Into::into),
                    share_type,
                    action,
                    share_target,
                    follow_count,
                },
            ),
            RawEvent::Gift(gift) => (&self.metrics.gifts, EventKind::Gift(gift)),
            RawEvent::GiftSort(sort) => (&self.metrics.gift_sorts, EventKind::GiftSort(sort)),
            RawEvent::RoomDataSync(sync) => {
                (&self.metrics.room_data_sync, EventKind::RoomDataSync(sync))
            }
            RawEvent::LowPcuGuide(guide) => {
                (&self.metrics.low_pcu_guides, EventKind::LowPcuGuide(guide))
            }
            RawEvent::LowPcuGuideChat(chat) => (
                &self.metrics.low_pcu_guide_chats,
                EventKind::LowPcuGuideChat(chat),
            ),
            RawEvent::ResidentGuest(guest) => (
                &self.metrics.resident_guests,
                EventKind::ResidentGuest(guest),
            ),
            RawEvent::RoomCommentTopic(topic) => (
                &self.metrics.room_comment_topics,
                EventKind::RoomCommentTopic(topic),
            ),
            RawEvent::KnownOpaque(event) => {
                (&self.metrics.known_opaque, EventKind::KnownOpaque(event))
            }
            RawEvent::Unknown {
                method,
                payload_len,
            } => (
                &self.metrics.unknown_messages,
                EventKind::Unknown {
                    method,
                    payload_len,
                },
            ),
        };
        counter.fetch_add(1, Ordering::Relaxed);
        self.emit(queue, event)?;
        Ok(false)
    }

    fn emit(&self, queue: &BoundedEventQueue, kind: EventKind) -> Result<(), SessionError> {
        let now = now_ms();
        let sequence = self.next_event_sequence.fetch_add(1, Ordering::Relaxed);
        let event = EventEnvelope {
            id: format!("{}:{now}:{sequence}", self.config.room_id),
            room_id: self.config.room_id.clone(),
            timestamp: now,
            received_at: now,
            kind,
        };
        match queue.try_emit(event) {
            Ok(()) => Ok(()),
            Err(crate::queue::QueueError::Full) => {
                self.metrics.queue_dropped.fetch_add(1, Ordering::Relaxed);
                Ok(())
            }
            Err(crate::queue::QueueError::Closed) => Err(SessionError::QueueClosed),
        }
    }

    fn emit_status(
        &self,
        queue: &BoundedEventQueue,
        current: &mut LiveStatus,
        next: LiveStatus,
        reason: impl Into<String>,
    ) -> Result<(), SessionError> {
        let previous = std::mem::replace(current, next.clone());
        self.metrics.live_status.fetch_add(1, Ordering::Relaxed);
        self.emit(
            queue,
            EventKind::LiveStatus {
                status: next,
                reason: reason.into(),
                previous: Some(previous),
            },
        )
    }

    async fn schedule_reconnect(
        &self,
        queue: &BoundedEventQueue,
        current: &mut LiveStatus,
        attempt: &mut u32,
        endpoint_index: &mut usize,
        stop: &mut watch::Receiver<bool>,
    ) -> Result<bool, SessionError> {
        if !self.config.auto_reconnect {
            return Ok(false);
        }
        self.emit_status(queue, current, LiveStatus::Reconnecting, "connect failed")?;
        *endpoint_index = endpoint_index.wrapping_add(1);
        self.wait_reconnect(queue, current, attempt, stop).await
    }

    async fn wait_reconnect(
        &self,
        _queue: &BoundedEventQueue,
        _current: &mut LiveStatus,
        attempt: &mut u32,
        stop: &mut watch::Receiver<bool>,
    ) -> Result<bool, SessionError> {
        let Some(delay) = self.config.reconnect.delay_for(*attempt) else {
            return Ok(false);
        };
        *attempt = attempt.saturating_add(1);
        self.metrics.reconnects.fetch_add(1, Ordering::Relaxed);
        tokio::select! {
            _ = tokio::time::sleep(delay) => Ok(true),
            changed = stop.changed() => Ok(!(changed.is_err() || *stop.borrow())),
        }
    }

    fn report(&self, outcome: RunOutcome) -> SessionReport {
        SessionReport {
            outcome,
            metrics: self.metrics.snapshot(),
        }
    }
}

enum ConnectionOutcome {
    Ended,
    Stopped,
    Disconnected(String),
}

fn normalize_event_time(event_time: u64) -> Option<i64> {
    if event_time == 0 {
        None
    } else if event_time < 1_000_000_000_000 {
        Some((event_time as i64).saturating_mul(1_000))
    } else {
        i64::try_from(event_time).ok()
    }
}

fn insert_header(
    headers: &mut tokio_tungstenite::tungstenite::http::HeaderMap,
    name: &str,
    value: &str,
) -> Result<(), SessionError> {
    let name =
        HeaderName::from_bytes(name.as_bytes()).map_err(|error| SessionError::InvalidHeader {
            name: name.to_string(),
            reason: error.to_string(),
        })?;
    let value = HeaderValue::from_str(value).map_err(|error| SessionError::InvalidHeader {
        name: name.to_string(),
        reason: error.to_string(),
    })?;
    headers.insert(name, value);
    Ok(())
}

fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_millis() as i64)
        .unwrap_or_default()
}

fn handshake_error(error: tokio_tungstenite::tungstenite::Error) -> SessionError {
    use tokio_tungstenite::tungstenite::Error;
    SessionError::WebSocket(match error {
        Error::Http(response) => format!("HTTP {}", response.status().as_u16()),
        Error::Io(e) => format!("I/O {:?}", e.kind()),
        Error::Tls(_) => "TLS handshake failed".into(),
        _ => "WebSocket handshake failed".into(),
    })
}

fn classify_session_connect_error(error: &SessionError) -> String {
    match error {
        SessionError::WebSocket(message) => message.clone(),
        other => other.to_string(),
    }
}

fn normalize_proxy_url(proxy: &str) -> Result<String, SessionError> {
    let proxy = proxy.trim();
    if proxy.is_empty() {
        return Err(SessionError::InvalidUrl("HTTP proxy is empty".to_string()));
    }
    if proxy.contains("://") {
        Ok(proxy.to_string())
    } else {
        Ok(format!("http://{proxy}"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::events::User;

    #[test]
    fn builds_url_with_cursor_internal_ext_and_signature() {
        let config = SessionConfig::new(
            "7001",
            "9001",
            Arc::new(crate::signing::NoopSigningProvider),
        );
        let signature = Signature {
            query_params: BTreeMap::from([("signature".to_string(), "abc".to_string())]),
            headers: BTreeMap::new(),
        };
        let url = build_ws_url(
            "wss://example.test/webcast/im/push/v2/",
            &config,
            "cursor-1",
            "ext-1",
            &signature,
        )
        .unwrap();
        let pairs = url.query_pairs().collect::<BTreeMap<_, _>>();
        assert_eq!(
            pairs.get("room_id").map(|value| value.as_ref()),
            Some("7001")
        );
        assert_eq!(
            pairs.get("cursor").map(|value| value.as_ref()),
            Some("cursor-1")
        );
        assert_eq!(
            pairs.get("internal_ext").map(|value| value.as_ref()),
            Some("ext-1")
        );
        assert_eq!(
            pairs.get("signature").map(|value| value.as_ref()),
            Some("abc")
        );
    }

    #[test]
    fn event_time_normalizes_seconds_and_milliseconds() {
        assert_eq!(normalize_event_time(0), None);
        assert_eq!(normalize_event_time(1_798_700_004), Some(1_798_700_004_000));
        assert_eq!(
            normalize_event_time(1_798_700_004_900),
            Some(1_798_700_004_900)
        );
    }

    #[test]
    fn user_conversion_preserves_fans_club() {
        let raw = RawEvent::Chat {
            user: douyin_live_proto::RawUser {
                id: "1".to_string(),
                short_id: "2".to_string(),
                nickname: "小A".to_string(),
                avatar: None,
                sec_uid: None,
                pay_level: 3,
                fans_club: Some(douyin_live_proto::RawFansClub {
                    name: "星光".to_string(),
                    level: 9,
                    status: 1,
                    anchor_id: "42".to_string(),
                }),
            },
            content: "x".to_string(),
            event_time: 0,
            rtf_content: None,
        };
        let RawEvent::Chat { user, .. } = raw else {
            unreachable!()
        };
        let user: User = user.into();
        assert_eq!(user.fans_club.unwrap().level, 9);
    }
}
