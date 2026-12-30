use clap::{ArgAction, Args, Parser, Subcommand, ValueEnum};
use douyin_live_proto::{decode_frame, decode_message_payload, DecodedFrame, DecoderConfig};
use douyin_live_sdk::credentials::{Credentials, DEFAULT_LIVE_HOMEPAGE};
use douyin_live_sdk::room::{parse_room_reference, HttpRoomResolver, RoomResolver};
use douyin_live_sdk::session::{HeartbeatMode, Session, SessionConfig};
use douyin_live_sdk::signing::{
    HttpSigningProvider, NativeWebSocketSigningProvider, NoopSigningProvider, SigningProvider,
    StaticSigningProvider,
};
use douyin_live_sdk::webhook::{serve, WebhookConfig, WebhookState};
use serde::Serialize;
use serde_json::{json, Value};
use std::fmt;
use std::fs;
use std::io::{self, IsTerminal, Read, Write};
use std::net::SocketAddr;
use std::path::{Path, PathBuf};
use std::str::FromStr;
use std::sync::Arc;
use std::time::Duration;
use tokio::net::TcpListener;
use tokio::sync::watch;
use tracing_subscriber::EnvFilter;

const DEFAULT_HOMEPAGE: &str = "https://live.douyin.com/";
const DEFAULT_ENTER_ENDPOINT: &str = "https://live.douyin.com/webcast/room/web/enter/";

#[derive(Debug, Parser)]
#[command(
    name = "douyin-live-cli",
    version,
    about = "Native Rust CLI for Douyin live room resolution and danmaku collection"
)]
struct Cli {
    #[arg(short, long, action = ArgAction::Count, global = true)]
    verbose: u8,

    #[command(subcommand)]
    command: Command,
}

#[derive(Debug, Subcommand)]
enum Command {
    /// Resolve a numeric web room ID or Douyin live URL.
    Resolve(ResolveArgs),
    /// Connect to a room and emit one JSON event per line.
    Watch(Box<WatchArgs>),
    /// Run the DyHub-compatible webhook HTTP server.
    WebhookServer(WebhookServerArgs),
    /// Decode one binary or gzip-compressed PushFrame into JSON.
    DecodeFrame(DecodeFrameArgs),
}

#[derive(Debug, Args)]
struct ResolveArgs {
    /// Numeric web room ID or https://live.douyin.com/<id> URL.
    reference: String,

    /// Override the homepage warmed before calling the room endpoint.
    #[arg(long)]
    homepage: Option<String>,

    /// Override the room enter endpoint, primarily for local integration tests.
    #[arg(long)]
    enter_endpoint: Option<String>,
}

#[derive(Debug, Clone, Copy, ValueEnum)]
enum HeartbeatModeArg {
    Binary,
    #[value(name = "websocket-ping", alias = "ws-ping")]
    WebSocketPing,
}

impl From<HeartbeatModeArg> for HeartbeatMode {
    fn from(value: HeartbeatModeArg) -> Self {
        match value {
            HeartbeatModeArg::Binary => Self::Binary,
            HeartbeatModeArg::WebSocketPing => Self::WebSocketPing,
        }
    }
}

#[derive(Debug, Args)]
struct WatchArgs {
    /// Platform room ID used by the WebSocket request.
    #[arg(long)]
    room_id: String,

    /// Device/user identifier included in request parameters and signing input.
    #[arg(long, default_value = "0")]
    user_unique_id: String,

    /// WebSocket endpoint. Repeat to configure failover endpoints.
    #[arg(long = "endpoint", action = ArgAction::Append)]
    endpoints: Vec<String>,

    /// Static signature query parameter supplied by the caller.
    #[arg(long, env = "DOUYIN_SIGNATURE", hide_env_values = true)]
    signature: Option<String>,

    /// Generate the WebSocket signature in native Rust without an external runtime.
    #[arg(long)]
    native_signature: bool,

    /// User-owned HTTP signing service; the SDK never starts an external runtime.
    #[arg(long)]
    signer_url: Option<String>,

    /// Allow an unsigned local/mock connection. Not suitable for the real platform.
    #[arg(long)]
    allow_unsigned: bool,

    /// Optional request header token for --signer-url. Prefer DOUYIN_SIGNER_TOKEN.
    #[arg(long, env = "DOUYIN_SIGNER_TOKEN", hide = true)]
    signer_token: Option<String>,

    /// ttwid cookie value.
    #[arg(long, env = "DOUYIN_TTWID", hide_env_values = true)]
    ttwid: Option<String>,

    /// Disable automatic direct retrieval of a server-issued ttwid cookie. Use only for a controlled mock.
    #[arg(long)]
    no_auto_ttwid: bool,

    /// Additional cookie in NAME=VALUE form. Repeat for multiple cookies.
    #[arg(
        long,
        action = ArgAction::Append,
        env = "DOUYIN_COOKIE",
        hide_env_values = true
    )]
    cookie: Vec<String>,

    /// HTTP User-Agent header.
    #[arg(long)]
    user_agent: Option<String>,

    /// Origin header.
    #[arg(long)]
    origin: Option<String>,

    /// Referer header.
    #[arg(long)]
    referer: Option<String>,

    /// Additional WebSocket query parameter in KEY=VALUE form.
    #[arg(long = "query", action = ArgAction::Append)]
    query: Vec<String>,

    #[arg(long, value_enum, default_value_t = HeartbeatModeArg::Binary)]
    heartbeat_mode: HeartbeatModeArg,

    #[arg(long, default_value_t = 10_000, value_parser = parse_positive_u64)]
    heartbeat_interval_ms: u64,

    #[arg(long, default_value_t = 12_000, value_parser = parse_positive_u64)]
    connect_timeout_ms: u64,

    #[arg(long, default_value_t = 90_000, value_parser = parse_positive_u64)]
    idle_timeout_ms: u64,

    #[arg(long, default_value_t = 1_024, value_parser = parse_positive_usize)]
    queue_capacity: usize,

    /// Enable automatic reconnect (the default).
    #[arg(long, action = ArgAction::SetTrue, conflicts_with = "no_auto_reconnect")]
    auto_reconnect: bool,

    /// Disable automatic reconnect.
    #[arg(long, action = ArgAction::SetTrue, conflicts_with = "auto_reconnect")]
    no_auto_reconnect: bool,

    #[arg(long, default_value_t = 3_000, value_parser = parse_nonnegative_u64)]
    reconnect_base_ms: u64,

    #[arg(long, default_value_t = 60_000, value_parser = parse_positive_u64)]
    reconnect_max_ms: u64,

    /// Zero means unlimited reconnect attempts.
    #[arg(long, default_value_t = 0)]
    max_reconnect_attempts: u32,

    /// Stop successfully after emitting this many JSON event lines.
    #[arg(long, value_parser = parse_positive_u64)]
    max_events: Option<u64>,
}

#[derive(Debug, Args)]
struct WebhookServerArgs {
    /// Loopback address to listen on.
    #[arg(long, default_value = "127.0.0.1:8787")]
    bind: SocketAddr,

    /// HMAC secret for DyHub requests. If omitted, signatures are not verified.
    #[arg(long, env = "DYHUB_WEBHOOK_SECRET", hide_env_values = true)]
    dyhub_secret: Option<String>,

    /// Room ID allowed by the default router configuration.
    #[arg(long)]
    room_id: Option<String>,
}

#[derive(Debug, Args)]
struct DecodeFrameArgs {
    /// Binary input file. Omit or pass '-' to read standard input.
    input: Option<PathBuf>,

    /// Decode an ASCII hex dump instead of raw binary input.
    #[arg(long)]
    hex: bool,

    #[arg(long, value_parser = parse_positive_usize)]
    max_frame_bytes: Option<usize>,

    #[arg(long, value_parser = parse_positive_usize)]
    max_decompressed_bytes: Option<usize>,
}

#[derive(Debug)]
enum CliError {
    Message(String),
    Io(io::Error),
    Json(serde_json::Error),
}

impl fmt::Display for CliError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Message(message) => formatter.write_str(message),
            Self::Io(error) => write!(formatter, "{error}"),
            Self::Json(error) => write!(formatter, "{error}"),
        }
    }
}

impl std::error::Error for CliError {}

impl From<io::Error> for CliError {
    fn from(error: io::Error) -> Self {
        Self::Io(error)
    }
}

impl From<serde_json::Error> for CliError {
    fn from(error: serde_json::Error) -> Self {
        Self::Json(error)
    }
}

type Result<T> = std::result::Result<T, CliError>;

#[tokio::main]
async fn main() {
    let cli = Cli::parse();
    init_tracing(cli.verbose);
    if let Err(error) = run(cli).await {
        eprintln!("error: {error}");
        std::process::exit(2);
    }
}

async fn run(cli: Cli) -> Result<()> {
    match cli.command {
        Command::Resolve(args) => run_resolve(args).await,
        Command::Watch(args) => run_watch(*args).await,
        Command::WebhookServer(args) => run_webhook_server(args).await,
        Command::DecodeFrame(args) => run_decode_frame(args),
    }
}

fn init_tracing(verbosity: u8) {
    let default_filter = match verbosity {
        0 => "warn",
        1 => "info",
        2 => "debug",
        _ => "trace",
    };
    let filter =
        EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new(default_filter));
    let _ = tracing_subscriber::fmt()
        .with_env_filter(filter)
        .with_writer(io::stderr)
        .with_ansi(false)
        .try_init();
}

async fn run_resolve(args: ResolveArgs) -> Result<()> {
    let reference = parse_room_reference(&args.reference)
        .map_err(|error| CliError::Message(error.to_string()))?;
    let resolver = if args.homepage.is_some() || args.enter_endpoint.is_some() {
        HttpRoomResolver::with_endpoints(
            args.homepage.as_deref().unwrap_or_else(|| {
                if args.enter_endpoint.is_some() {
                    ""
                } else {
                    DEFAULT_HOMEPAGE
                }
            }),
            args.enter_endpoint
                .as_deref()
                .unwrap_or(DEFAULT_ENTER_ENDPOINT),
        )
    } else {
        HttpRoomResolver::new()
    }
    .map_err(|error| CliError::Message(error.to_string()))?;
    let resolved = resolver
        .resolve(&reference)
        .await
        .map_err(|error| CliError::Message(error.to_string()))?;
    write_json_line(&resolved)
}

async fn run_watch(args: WatchArgs) -> Result<()> {
    let mut config = build_session_config(&args)?;
    if !args.no_auto_ttwid && config.signing.name() != "none" && !config.credentials.has_ttwid() {
        tracing::info!("requesting a server-issued ttwid cookie directly from live.douyin.com");
        config
            .credentials
            .ensure_ttwid(DEFAULT_LIVE_HOMEPAGE, Duration::from_secs(12))
            .await
            .map_err(|error| {
                CliError::Message(format!(
                    "automatic ttwid acquisition failed: {error}; provide --ttwid/DOUYIN_TTWID or use --no-auto-ttwid for a controlled mock"
                ))
            })?;
    }
    if config.signing.name() == "none" {
        tracing::warn!(
            "unsigned mode enabled; real platform connections will normally be rejected"
        );
    }
    let (session, mut receiver) = Session::new(config);
    let (stop_sender, stop_receiver) = watch::channel(false);
    let run_future = session.run(stop_receiver);
    tokio::pin!(run_future);

    let mut emitted = 0_u64;
    let mut stopping_after_limit = false;
    let mut ctrl_c_seen = false;
    let run_result = loop {
        tokio::select! {
            result = &mut run_future => break result,
            signal = tokio::signal::ctrl_c(), if !ctrl_c_seen => {
                match signal {
                    Ok(()) => {
                        ctrl_c_seen = true;
                        let _ = stop_sender.send(true);
                    }
                    Err(error) => return Err(CliError::Message(format!("failed to listen for Ctrl-C: {error}"))),
                }
            }
            Some(event) = receiver.recv() => {
                if args.max_events.is_some_and(|limit| emitted >= limit) {
                    continue;
                }
                match write_json_line(&event) {
                    Ok(()) => {
                        emitted = emitted.saturating_add(1);
                        if args.max_events.is_some_and(|limit| emitted >= limit)
                            && !stopping_after_limit
                        {
                            stopping_after_limit = true;
                            let _ = stop_sender.send(true);
                        }
                    }
                    Err(CliError::Io(error)) if error.kind() == io::ErrorKind::BrokenPipe => {
                        let _ = stop_sender.send(true);
                        return Ok(());
                    }
                    Err(error) => return Err(error),
                }
            }
        }
    };

    while let Ok(event) = receiver.try_recv() {
        if args.max_events.is_some_and(|limit| emitted >= limit) {
            break;
        }
        match write_json_line(&event) {
            Ok(()) => emitted = emitted.saturating_add(1),
            Err(CliError::Io(error)) if error.kind() == io::ErrorKind::BrokenPipe => {
                return Ok(());
            }
            Err(error) => return Err(error),
        }
    }

    let report = run_result.map_err(|error| CliError::Message(error.to_string()))?;
    let exhausted = report.outcome == douyin_live_sdk::session::RunOutcome::Exhausted;
    eprintln!(
        "{}",
        serde_json::to_string(&json!({
            "type": "session_report",
            "report": report,
        }))?
    );
    if exhausted {
        return Err(CliError::Message(
            "session exhausted its reconnect attempts".to_string(),
        ));
    }
    Ok(())
}

fn build_session_config(args: &WatchArgs) -> Result<SessionConfig> {
    if args.room_id.trim().is_empty() {
        return Err(CliError::Message("--room-id must not be empty".to_string()));
    }
    let signing = build_signing_provider(args)?;
    let mut config = SessionConfig::new(&args.room_id, &args.user_unique_id, signing);
    if !args.endpoints.is_empty() {
        config.ws_endpoints = args.endpoints.clone();
    }
    config.heartbeat_mode = args.heartbeat_mode.into();
    config.heartbeat_interval = Duration::from_millis(args.heartbeat_interval_ms);
    config.connect_timeout = Duration::from_millis(args.connect_timeout_ms);
    config.idle_timeout = Duration::from_millis(args.idle_timeout_ms);
    config.queue_capacity = args.queue_capacity;
    config.auto_reconnect = args.auto_reconnect || !args.no_auto_reconnect;
    config.reconnect.base_delay = Duration::from_millis(args.reconnect_base_ms);
    config.reconnect.max_delay = Duration::from_millis(args.reconnect_max_ms);
    config.reconnect.max_attempts = args.max_reconnect_attempts;
    config.credentials = build_credentials(args)?;
    config.query_overrides = parse_assignments(&args.query, "query")?;
    Ok(config)
}

fn build_signing_provider(args: &WatchArgs) -> Result<Arc<dyn SigningProvider>> {
    let selected = usize::from(args.signature.is_some())
        + usize::from(args.native_signature)
        + usize::from(args.signer_url.is_some())
        + usize::from(args.allow_unsigned);
    if selected == 0 {
        return Err(CliError::Message(
            "choose one signing source: --native-signature, --signature, --signer-url, or --allow-unsigned"
                .to_string(),
        ));
    }
    if selected > 1 {
        return Err(CliError::Message(
            "--native-signature, --signature, --signer-url, and --allow-unsigned are mutually exclusive"
                .to_string(),
        ));
    }
    if args.native_signature {
        return Ok(Arc::new(NativeWebSocketSigningProvider::new()));
    }
    if let Some(signature) = &args.signature {
        return Ok(Arc::new(StaticSigningProvider::signature(
            signature.clone(),
        )));
    }
    if let Some(endpoint) = &args.signer_url {
        let mut provider = HttpSigningProvider::new(endpoint.clone())
            .map_err(|error| CliError::Message(error.to_string()))?;
        let token = args.signer_token.clone().filter(|token| !token.is_empty());
        if let Some(token) = token {
            provider = provider.with_bearer_token(token);
        }
        return Ok(Arc::new(provider));
    }
    Ok(Arc::new(NoopSigningProvider))
}

fn build_credentials(args: &WatchArgs) -> Result<Credentials> {
    let mut credentials = Credentials::default();
    if let Some(ttwid) = &args.ttwid {
        credentials = credentials.with_ttwid(ttwid.clone());
    }
    for cookie in &args.cookie {
        let (name, value) = parse_assignment(cookie, "cookie")?;
        credentials = credentials.with_cookie(name.to_string(), value.to_string());
    }
    credentials.user_agent = args.user_agent.clone();
    credentials.origin = args.origin.clone();
    credentials.referer = args.referer.clone();
    Ok(credentials)
}

async fn run_webhook_server(args: WebhookServerArgs) -> Result<()> {
    let listener = TcpListener::bind(args.bind).await?;
    let local_address = listener.local_addr()?;
    let secret = args.dyhub_secret.filter(|secret| !secret.is_empty());
    if secret.is_none() {
        tracing::warn!(
            "webhook HMAC verification is disabled because no DyHub secret was configured"
        );
    }
    let state = WebhookState::new(WebhookConfig {
        dyhub_secret: secret,
        default_room_id: args.room_id,
        ..WebhookConfig::default()
    });
    eprintln!("DyHub webhook server listening on http://{local_address}");
    let server = serve(listener, state);
    tokio::pin!(server);
    tokio::select! {
        result = &mut server => result.map_err(CliError::from),
        signal = tokio::signal::ctrl_c() => {
            signal.map_err(|error| CliError::Message(format!("failed to listen for Ctrl-C: {error}")))
        }
    }
}

fn run_decode_frame(args: DecodeFrameArgs) -> Result<()> {
    let bytes = read_frame_input(args.input.as_deref(), args.hex)?;
    let mut config = DecoderConfig::default();
    if let Some(limit) = args.max_frame_bytes {
        config.max_frame_bytes = limit;
    }
    if let Some(limit) = args.max_decompressed_bytes {
        config.max_decompressed_bytes = limit;
    }
    let decoded =
        decode_frame(&bytes, &config).map_err(|error| CliError::Message(error.to_string()))?;
    write_json_line(&decoded_frame_to_json(decoded))
}

fn read_frame_input(input: Option<&Path>, from_hex: bool) -> Result<Vec<u8>> {
    let mut bytes = Vec::new();
    match input {
        Some(path) if path != Path::new("-") => bytes = fs::read(path)?,
        Some(_) => {
            io::stdin().read_to_end(&mut bytes)?;
        }
        None if io::stdin().is_terminal() => {
            return Err(CliError::Message(
                "no frame input supplied; pass a file or pipe binary data on stdin".to_string(),
            ));
        }
        None => {
            io::stdin().read_to_end(&mut bytes)?;
        }
    }
    if from_hex {
        let text = String::from_utf8(bytes)
            .map_err(|_| CliError::Message("hex input is not valid UTF-8".to_string()))?;
        decode_hex(&text)
    } else {
        Ok(bytes)
    }
}

fn decode_hex(input: &str) -> Result<Vec<u8>> {
    let compact = input
        .chars()
        .filter(|character| !character.is_whitespace())
        .collect::<String>();
    if compact.len() % 2 != 0 {
        return Err(CliError::Message(
            "hex input must contain an even number of digits".to_string(),
        ));
    }
    let mut output = Vec::with_capacity(compact.len() / 2);
    for pair in compact.as_bytes().chunks_exact(2) {
        let pair = std::str::from_utf8(pair)
            .map_err(|_| CliError::Message("hex input is not ASCII".to_string()))?;
        let byte = u8::from_str_radix(pair, 16).map_err(|_| {
            CliError::Message("hex input contains a non-hexadecimal digit".to_string())
        })?;
        output.push(byte);
    }
    Ok(output)
}

fn decoded_frame_to_json(decoded: DecodedFrame) -> Value {
    match decoded {
        DecodedFrame::Heartbeat => json!({ "kind": "heartbeat" }),
        DecodedFrame::Ack { log_id, payload } => json!({
            "kind": "ack",
            "logId": log_id,
            "payloadHex": encode_hex(&payload),
            "payloadUtf8": String::from_utf8(payload).ok(),
        }),
        DecodedFrame::Unknown {
            payload_type,
            payload_len,
        } => json!({
            "kind": "unknown",
            "payloadType": payload_type,
            "payloadLen": payload_len,
        }),
        DecodedFrame::Response {
            frame,
            response,
            compressed,
            decompressed_len,
        } => {
            let headers = frame
                .headers_list
                .into_iter()
                .map(|header| json!({ "key": header.key, "value": header.value }))
                .collect::<Vec<_>>();
            let mut messages = Vec::with_capacity(response.messages_list.len());
            let mut message_errors = Vec::new();
            for message in response.messages_list {
                match decode_message_payload(&message.method, &message.payload) {
                    Ok(event) => messages.push(json!({
                        "method": message.method,
                        "msgId": message.msg_id,
                        "event": event,
                    })),
                    Err(error) => message_errors.push(json!({
                        "method": message.method,
                        "msgId": message.msg_id,
                        "error": error.to_string(),
                    })),
                }
            }
            json!({
                "kind": "response",
                "compressed": compressed,
                "decompressedLen": decompressed_len,
                "frame": {
                    "seqId": frame.seq_id,
                    "logId": frame.log_id,
                    "service": frame.service,
                    "method": frame.method,
                    "headersList": headers,
                    "payloadEncoding": frame.payload_encoding,
                    "payloadType": frame.payload_type,
                    "payloadLen": frame.payload.len(),
                },
                "response": {
                    "cursor": response.cursor,
                    "fetchInterval": response.fetch_interval,
                    "now": response.now,
                    "internalExt": response.internal_ext,
                    "fetchType": response.fetch_type,
                    "routeParams": response.route_params,
                    "heartbeatDuration": response.heartbeat_duration,
                    "needAck": response.need_ack,
                    "pushServer": response.push_server,
                    "liveCursor": response.live_cursor,
                    "historyNoMore": response.history_no_more,
                },
                "messages": messages,
                "messageErrors": message_errors,
            })
        }
    }
}

fn encode_hex(bytes: &[u8]) -> String {
    const DIGITS: &[u8; 16] = b"0123456789abcdef";
    let mut output = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        output.push(DIGITS[usize::from(byte >> 4)] as char);
        output.push(DIGITS[usize::from(byte & 0x0f)] as char);
    }
    output
}

fn parse_assignments(
    values: &[String],
    label: &str,
) -> Result<std::collections::BTreeMap<String, String>> {
    let mut parsed = std::collections::BTreeMap::new();
    for value in values {
        let (key, content) = parse_assignment(value, label)?;
        parsed.insert(key.to_string(), content.to_string());
    }
    Ok(parsed)
}

fn parse_assignment<'a>(value: &'a str, label: &str) -> Result<(&'a str, &'a str)> {
    let Some((key, content)) = value.split_once('=') else {
        return Err(CliError::Message(format!(
            "--{label} value must use KEY=VALUE syntax"
        )));
    };
    let key = key.trim();
    if key.is_empty() {
        return Err(CliError::Message(format!(
            "--{label} key must not be empty"
        )));
    }
    Ok((key, content))
}

fn write_json_line<T: Serialize>(value: &T) -> Result<()> {
    let stdout = io::stdout();
    let mut output = stdout.lock();
    serde_json::to_writer(&mut output, value)?;
    output.write_all(b"\n")?;
    output.flush()?;
    Ok(())
}

fn parse_positive_u64(value: &str) -> std::result::Result<u64, String> {
    let parsed = u64::from_str(value).map_err(|_| "expected a positive integer".to_string())?;
    if parsed == 0 {
        return Err("expected a value greater than zero".to_string());
    }
    Ok(parsed)
}

fn parse_nonnegative_u64(value: &str) -> std::result::Result<u64, String> {
    u64::from_str(value).map_err(|_| "expected a non-negative integer".to_string())
}

fn parse_positive_usize(value: &str) -> std::result::Result<usize, String> {
    let parsed = usize::from_str(value).map_err(|_| "expected a positive integer".to_string())?;
    if parsed == 0 {
        return Err("expected a value greater than zero".to_string());
    }
    Ok(parsed)
}

#[cfg(test)]
mod tests {
    use super::*;
    use clap::Parser;
    use douyin_live_proto::encode_heartbeat;
    use douyin_live_sdk::events::LiveStatus;

    #[test]
    fn parses_all_subcommand_shapes() {
        let resolve = Cli::try_parse_from([
            "douyin-live-cli",
            "resolve",
            "https://live.douyin.com/12345",
            "--enter-endpoint",
            "http://127.0.0.1:9000/enter",
        ])
        .unwrap();
        assert!(matches!(resolve.command, Command::Resolve(_)));

        let watch = Cli::try_parse_from([
            "douyin-live-cli",
            "watch",
            "--room-id",
            "7",
            "--endpoint",
            "ws://127.0.0.1:9000/",
            "--allow-unsigned",
            "--heartbeat-mode",
            "websocket-ping",
            "--max-events",
            "2",
        ])
        .unwrap();
        let Command::Watch(args) = watch.command else {
            panic!("expected watch command");
        };
        assert_eq!(args.room_id, "7");
        assert_eq!(args.endpoints, vec!["ws://127.0.0.1:9000/"]);
        assert!(args.allow_unsigned);
        assert_eq!(args.max_events, Some(2));
        assert!(matches!(
            args.heartbeat_mode,
            HeartbeatModeArg::WebSocketPing
        ));

        let no_auto_ttwid = Cli::try_parse_from([
            "douyin-live-cli",
            "watch",
            "--room-id",
            "7",
            "--native-signature",
            "--no-auto-ttwid",
        ])
        .unwrap();
        let Command::Watch(args) = no_auto_ttwid.command else {
            panic!("expected watch command");
        };
        assert!(args.no_auto_ttwid);

        let webhook =
            Cli::try_parse_from(["douyin-live-cli", "webhook-server", "--bind", "127.0.0.1:0"])
                .unwrap();
        let Command::WebhookServer(args) = webhook.command else {
            panic!("expected webhook-server command");
        };
        assert_eq!(args.bind.port(), 0);
    }

    #[test]
    fn watch_requires_explicit_signing_choice() {
        let cli = Cli::try_parse_from([
            "douyin-live-cli",
            "watch",
            "--room-id",
            "7",
            "--endpoint",
            "ws://127.0.0.1:9/",
        ])
        .unwrap();
        let Command::Watch(args) = cli.command else {
            panic!("expected watch command");
        };
        let error = build_session_config(&args).unwrap_err();
        assert!(error.to_string().contains("choose one signing source"));

        let cli = Cli::try_parse_from([
            "douyin-live-cli",
            "watch",
            "--room-id",
            "7",
            "--signature",
            "test-signature",
        ])
        .unwrap();
        let Command::Watch(args) = cli.command else {
            panic!("expected watch command");
        };
        let config = build_session_config(&args).unwrap();
        assert_eq!(config.signing.name(), "static");

        let cli = Cli::try_parse_from([
            "douyin-live-cli",
            "watch",
            "--room-id",
            "7",
            "--native-signature",
        ])
        .unwrap();
        let Command::Watch(args) = cli.command else {
            panic!("expected watch command");
        };
        let config = build_session_config(&args).unwrap();
        assert_eq!(config.signing.name(), "native");

        let cli = Cli::try_parse_from([
            "douyin-live-cli",
            "watch",
            "--room-id",
            "7",
            "--allow-unsigned",
        ])
        .unwrap();
        let Command::Watch(args) = cli.command else {
            panic!("expected watch command");
        };
        assert_eq!(build_session_config(&args).unwrap().signing.name(), "none");
    }

    #[test]
    fn signing_sources_are_mutually_exclusive_and_auto_reconnect_flags_conflict() {
        let cli = Cli::try_parse_from([
            "douyin-live-cli",
            "watch",
            "--room-id",
            "7",
            "--allow-unsigned",
            "--signature",
            "abc",
        ])
        .unwrap();
        let Command::Watch(args) = cli.command else {
            panic!("expected watch command");
        };
        assert!(build_session_config(&args).is_err());

        let cli = Cli::try_parse_from([
            "douyin-live-cli",
            "watch",
            "--room-id",
            "7",
            "--native-signature",
            "--allow-unsigned",
        ])
        .unwrap();
        let Command::Watch(args) = cli.command else {
            panic!("expected watch command");
        };
        assert!(build_session_config(&args).is_err());

        assert!(Cli::try_parse_from([
            "douyin-live-cli",
            "watch",
            "--room-id",
            "7",
            "--allow-unsigned",
            "--auto-reconnect",
            "--no-auto-reconnect",
        ])
        .is_err());
    }

    #[test]
    fn credentials_and_query_overrides_are_parsed_without_logging_values() {
        let cli = Cli::try_parse_from([
            "douyin-live-cli",
            "watch",
            "--room-id",
            "7",
            "--allow-unsigned",
            "--ttwid",
            "secret-ttwid",
            "--cookie",
            "sid=secret-session",
            "--query",
            "device=test",
        ])
        .unwrap();
        let Command::Watch(args) = cli.command else {
            panic!("expected watch command");
        };
        let config = build_session_config(&args).unwrap();
        assert_eq!(
            config.credentials.cookie_header().as_deref(),
            Some("ttwid=secret-ttwid; sid=secret-session")
        );
        assert_eq!(
            config.query_overrides.get("device").map(String::as_str),
            Some("test")
        );
        let debug = format!("{config:?}");
        assert!(!debug.contains("secret-ttwid"));
        assert!(!debug.contains("secret-session"));
    }

    #[test]
    fn decode_hex_validates_input() {
        assert_eq!(decode_hex("0a ff\n10").unwrap(), vec![0x0a, 0xff, 0x10]);
        assert!(decode_hex("0").is_err());
        assert!(decode_hex("zz").is_err());
    }

    #[test]
    fn heartbeat_decodes_to_json_shape() {
        let bytes = encode_heartbeat();
        let decoded = decode_frame(&bytes, &DecoderConfig::default()).unwrap();
        assert_eq!(
            decoded_frame_to_json(decoded),
            json!({ "kind": "heartbeat" })
        );
    }

    #[test]
    fn resolve_uses_shared_room_reference_parser() {
        let reference = parse_room_reference("12345").unwrap();
        assert_eq!(reference.web_rid, "12345");
        let room = douyin_live_sdk::room::RoomResolved {
            web_rid: "12345".to_string(),
            room_id: Some("7001".to_string()),
            owner_uid: None,
            anchor_name: None,
            title: None,
            status: LiveStatus::Live,
            raw_status_code: Some(2),
            status_field: "room.status".to_string(),
            observed_at_ms: 1,
        };
        assert_eq!(room.status, LiveStatus::Live);
    }
}
