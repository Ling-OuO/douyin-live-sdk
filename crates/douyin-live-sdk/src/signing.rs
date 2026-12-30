use async_trait::async_trait;
use reqwest::Client;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fmt;
use std::sync::atomic::{AtomicU8, Ordering};
use std::time::Duration;
use thiserror::Error;

pub const DEFAULT_WEBCAST_SDK_VERSION: &str = "1.0.14-beta.0";
const WEBSOCKET_MODE_FLAG: u8 = 1 << 6;
const ENVIRONMENT_CODE: u8 = 1;
const USER_BEHAVIOR_CODE: u8 = 14;
const CUSTOM_BASE64_ALPHABET: &[u8; 64] =
    b"Dkdpgh4ZKsQB80/Mfvw36XI1R25+WUAlEi7NLboqYTOPuzmFjJnryx9HVGcaStCe";

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SigningRequest {
    pub room_id: String,
    pub user_unique_id: String,
    pub timestamp_ms: i64,
    pub cursor: String,
    pub internal_ext: String,
}

#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Signature {
    #[serde(default)]
    pub query_params: BTreeMap<String, String>,
    #[serde(default)]
    pub headers: BTreeMap<String, String>,
}

impl fmt::Debug for Signature {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("Signature")
            .field(
                "query_param_names",
                &self.query_params.keys().collect::<Vec<_>>(),
            )
            .field("header_names", &self.headers.keys().collect::<Vec<_>>())
            .finish()
    }
}

#[derive(Debug, Error)]
pub enum SigningError {
    #[error("signature provider is not configured")]
    NotConfigured,
    #[error("signature request failed: {0}")]
    Transport(String),
    #[error("signature response was rejected: {0}")]
    Rejected(String),
    #[error("signature response was invalid: {0}")]
    InvalidResponse(String),
    #[error("signature input was invalid: {0}")]
    InvalidInput(String),
}

#[async_trait]
pub trait SigningProvider: Send + Sync {
    fn name(&self) -> &str;

    async fn sign(&self, request: &SigningRequest) -> Result<Signature, SigningError>;
}

/// No signing material is bundled. Unsigned sessions are useful only for a local
/// mock server or an explicitly supplied upstream URL.
#[derive(Debug, Default)]
pub struct NoopSigningProvider;

#[async_trait]
impl SigningProvider for NoopSigningProvider {
    fn name(&self) -> &str {
        "none"
    }

    async fn sign(&self, _request: &SigningRequest) -> Result<Signature, SigningError> {
        Ok(Signature::default())
    }
}

/// Explicitly supplied query parameters. This provider never generates a
/// platform signature and is intended for user-provided, authorized material.
#[derive(Clone, Default)]
pub struct StaticSigningProvider {
    params: BTreeMap<String, String>,
    headers: BTreeMap<String, String>,
}

impl fmt::Debug for StaticSigningProvider {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("StaticSigningProvider")
            .field("query_param_names", &self.params.keys().collect::<Vec<_>>())
            .field("header_names", &self.headers.keys().collect::<Vec<_>>())
            .finish()
    }
}

impl StaticSigningProvider {
    pub fn new(params: BTreeMap<String, String>) -> Self {
        Self {
            params,
            headers: BTreeMap::new(),
        }
    }

    pub fn with_header(mut self, key: impl Into<String>, value: impl Into<String>) -> Self {
        self.headers.insert(key.into(), value.into());
        self
    }

    pub fn signature(signature: impl Into<String>) -> Self {
        let mut params = BTreeMap::new();
        params.insert("signature".to_string(), signature.into());
        Self::new(params)
    }
}

#[async_trait]
impl SigningProvider for StaticSigningProvider {
    fn name(&self) -> &str {
        "static"
    }

    async fn sign(&self, _request: &SigningRequest) -> Result<Signature, SigningError> {
        Ok(Signature {
            query_params: self.params.clone(),
            headers: self.headers.clone(),
        })
    }
}

/// Calls a user-owned signing service. No JS runtime or proprietary signer is
/// embedded in this SDK.
#[derive(Clone)]
pub struct HttpSigningProvider {
    endpoint: String,
    bearer_token: Option<String>,
    client: Client,
    timeout: Duration,
}

impl fmt::Debug for HttpSigningProvider {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("HttpSigningProvider")
            .field("endpoint", &"<redacted>")
            .field(
                "bearer_token",
                &self.bearer_token.as_ref().map(|_| "<redacted>"),
            )
            .field("timeout", &self.timeout)
            .finish()
    }
}

impl HttpSigningProvider {
    pub fn new(endpoint: impl Into<String>) -> Result<Self, SigningError> {
        let client = Client::builder()
            .timeout(Duration::from_secs(10))
            .build()
            .map_err(|_| SigningError::Transport("client initialization failed".to_string()))?;
        Ok(Self {
            endpoint: endpoint.into(),
            bearer_token: None,
            client,
            timeout: Duration::from_secs(10),
        })
    }

    pub fn with_bearer_token(mut self, token: impl Into<String>) -> Self {
        self.bearer_token = Some(token.into());
        self
    }

    pub fn with_timeout(mut self, timeout: Duration) -> Self {
        self.timeout = timeout;
        self
    }
}

#[derive(Debug, Serialize)]
struct HttpSigningRequest<'a> {
    #[serde(flatten)]
    context: &'a SigningRequest,
    provider: &'a str,
}

#[async_trait]
impl SigningProvider for HttpSigningProvider {
    fn name(&self) -> &str {
        "http"
    }

    async fn sign(&self, request: &SigningRequest) -> Result<Signature, SigningError> {
        let mut builder =
            self.client
                .post(&self.endpoint)
                .timeout(self.timeout)
                .json(&HttpSigningRequest {
                    context: request,
                    provider: self.name(),
                });
        if let Some(token) = &self.bearer_token {
            builder = builder.bearer_auth(token);
        }
        let response = builder
            .send()
            .await
            .map_err(|error| transport_error(&error))?;
        let status = response.status();
        let body = response
            .bytes()
            .await
            .map_err(|error| transport_error(&error))?;
        if !status.is_success() {
            return Err(SigningError::Rejected(format!("HTTP {}", status.as_u16())));
        }
        serde_json::from_slice(&body)
            .map_err(|error| SigningError::InvalidResponse(error.to_string()))
    }
}

/// Generates the compact Douyin WebSocket `signature` without an external
/// JavaScript runtime. The signer keeps a per-session six-bit counter and uses
/// process randomness for the remaining protocol bytes.
pub struct NativeWebSocketSigningProvider {
    sdk_version: String,
    counter: AtomicU8,
}

impl fmt::Debug for NativeWebSocketSigningProvider {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("NativeWebSocketSigningProvider")
            .field("sdk_version", &self.sdk_version)
            .field("counter", &self.counter.load(Ordering::Relaxed))
            .finish()
    }
}

impl Default for NativeWebSocketSigningProvider {
    fn default() -> Self {
        Self::new()
    }
}

impl NativeWebSocketSigningProvider {
    pub fn new() -> Self {
        Self {
            sdk_version: DEFAULT_WEBCAST_SDK_VERSION.to_string(),
            counter: AtomicU8::new(0),
        }
    }

    pub fn with_sdk_version(mut self, sdk_version: impl Into<String>) -> Self {
        self.sdk_version = sdk_version.into();
        self
    }

    pub fn sdk_version(&self) -> &str {
        &self.sdk_version
    }
}

#[async_trait]
impl SigningProvider for NativeWebSocketSigningProvider {
    fn name(&self) -> &str {
        "native"
    }

    async fn sign(&self, request: &SigningRequest) -> Result<Signature, SigningError> {
        let x_ms_stub =
            websocket_x_ms_stub(&request.room_id, &request.user_unique_id, &self.sdk_version);
        let counter = self.counter.fetch_add(1, Ordering::Relaxed).wrapping_add(1) & 0x3f;
        let random_flag = random_byte() & 1 != 0;
        let payload_random = random_byte_excluding_ff();
        let key_random = random_byte_excluding_ff();
        let signature =
            sign_with_values(&x_ms_stub, counter, random_flag, payload_random, key_random)?;
        Ok(Signature {
            query_params: BTreeMap::from([(String::from("signature"), signature)]),
            headers: BTreeMap::new(),
        })
    }
}

pub fn canonical_websocket_signing_input(
    room_id: &str,
    user_unique_id: &str,
    sdk_version: &str,
) -> String {
    format!(
        "live_id=1,aid=6383,version_code=180800,webcast_sdk_version={sdk_version},room_id={room_id},sub_room_id=,sub_channel_id=,did_rule=3,user_unique_id={user_unique_id},device_platform=web,device_type=,ac=,identity=audience"
    )
}

pub fn websocket_x_ms_stub(room_id: &str, user_unique_id: &str, sdk_version: &str) -> String {
    let input = canonical_websocket_signing_input(room_id, user_unique_id, sdk_version);
    md5_hex(input.as_bytes())
}

pub fn sign_with_values(
    x_ms_stub: &str,
    counter: u8,
    random_flag: bool,
    payload_random: u8,
    key_random: u8,
) -> Result<String, SigningError> {
    let stub_bytes = decode_md5_stub(x_ms_stub)?;
    let stub_digest = md5::compute(stub_bytes);
    let empty_body_digest = double_md5(&[]);
    let mut payload = [
        counter & 0x3f,
        0,
        ENVIRONMENT_CODE,
        USER_BEHAVIOR_CODE,
        empty_body_digest[14],
        empty_body_digest[15],
        stub_digest.0[14],
        stub_digest.0[15],
        payload_random,
        0,
    ];
    for index in 0..payload.len() - 1 {
        payload[9] ^= payload[index];
    }

    let encrypted = rc4_single_byte(&payload, key_random);
    let mut output = Vec::with_capacity(2 + encrypted.len());
    let mut flags = WEBSOCKET_MODE_FLAG;
    if random_flag {
        flags |= 1 << 4;
    }
    output.push(flags);
    output.push(key_random);
    output.extend_from_slice(&encrypted);
    Ok(custom_base64(&output))
}

fn decode_md5_stub(value: &str) -> Result<[u8; 16], SigningError> {
    if value.len() != 32 || !value.bytes().all(|byte| byte.is_ascii_hexdigit()) {
        return Err(SigningError::InvalidInput(
            "X-MS-STUB must be 32 hexadecimal characters".to_string(),
        ));
    }
    let mut decoded = [0u8; 16];
    for (index, pair) in value.as_bytes().chunks_exact(2).enumerate() {
        decoded[index] = (hex_nibble(pair[0]) << 4) | hex_nibble(pair[1]);
    }
    Ok(decoded)
}

fn hex_nibble(byte: u8) -> u8 {
    match byte {
        b'0'..=b'9' => byte - b'0',
        b'a'..=b'f' => byte - b'a' + 10,
        b'A'..=b'F' => byte - b'A' + 10,
        _ => unreachable!("validated hexadecimal input"),
    }
}

fn md5_hex(input: &[u8]) -> String {
    format!("{:x}", md5::compute(input))
}

fn double_md5(input: &[u8]) -> [u8; 16] {
    let first = md5::compute(input);
    md5::compute(first.0).0
}

fn rc4_single_byte(input: &[u8], key: u8) -> Vec<u8> {
    let mut state = [0u8; 256];
    for (index, value) in state.iter_mut().enumerate() {
        *value = index as u8;
    }
    let mut j = 0u8;
    for index in 0..256 {
        j = j.wrapping_add(state[index]).wrapping_add(key);
        state.swap(index, usize::from(j));
    }

    let mut i = 0u8;
    j = 0;
    let mut output = Vec::with_capacity(input.len());
    for byte in input {
        i = i.wrapping_add(1);
        j = j.wrapping_add(state[usize::from(i)]);
        state.swap(usize::from(i), usize::from(j));
        let index = state[usize::from(i)].wrapping_add(state[usize::from(j)]);
        output.push(*byte ^ state[usize::from(index)]);
    }
    output
}

fn custom_base64(input: &[u8]) -> String {
    let mut output = String::with_capacity((input.len() * 4).div_ceil(3));
    for chunk in input.chunks(3) {
        let first = u32::from(chunk[0]);
        let second = chunk.get(1).copied().map(u32::from).unwrap_or(0);
        let third = chunk.get(2).copied().map(u32::from).unwrap_or(0);
        let value = (first << 16) | (second << 8) | third;
        output.push(CUSTOM_BASE64_ALPHABET[((value >> 18) & 0x3f) as usize] as char);
        output.push(CUSTOM_BASE64_ALPHABET[((value >> 12) & 0x3f) as usize] as char);
        if chunk.len() > 1 {
            output.push(CUSTOM_BASE64_ALPHABET[((value >> 6) & 0x3f) as usize] as char);
        }
        if chunk.len() > 2 {
            output.push(CUSTOM_BASE64_ALPHABET[(value & 0x3f) as usize] as char);
        }
    }
    output
}

fn random_byte() -> u8 {
    fastrand::u32(..=u32::from(u8::MAX)) as u8
}

fn random_byte_excluding_ff() -> u8 {
    loop {
        let value = random_byte();
        if value != u8::MAX {
            return value;
        }
    }
}

fn transport_error(error: &reqwest::Error) -> SigningError {
    let kind = if error.is_timeout() {
        "timeout"
    } else if error.is_connect() {
        "connect"
    } else if error.is_body() {
        "body"
    } else {
        "request"
    };
    SigningError::Transport(kind.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn request() -> SigningRequest {
        SigningRequest {
            room_id: "1".to_string(),
            user_unique_id: "2".to_string(),
            timestamp_ms: 3,
            cursor: "c".to_string(),
            internal_ext: "i".to_string(),
        }
    }

    #[tokio::test]
    async fn noop_and_static_providers_are_explicit() {
        assert!(NoopSigningProvider
            .sign(&request())
            .await
            .unwrap()
            .query_params
            .is_empty());
        let static_provider = StaticSigningProvider::signature("signed");
        let signature = static_provider.sign(&request()).await.unwrap();
        assert_eq!(
            signature.query_params.get("signature").map(String::as_str),
            Some("signed")
        );
        let provider_debug = format!("{static_provider:?}");
        let signature_debug = format!("{signature:?}");
        assert!(!provider_debug.contains("signed"));
        assert!(!signature_debug.contains("signed"));
        assert!(signature_debug.contains("signature"));
    }

    #[tokio::test]
    async fn http_provider_errors_and_debug_output_do_not_leak_secrets() {
        use axum::http::StatusCode;
        use axum::routing::post;
        use axum::Router;

        let app = Router::new().route(
            "/sign",
            post(|| async {
                (
                    StatusCode::INTERNAL_SERVER_ERROR,
                    "secret-response-body-token",
                )
            }),
        );
        let listener = tokio::net::TcpListener::bind((std::net::Ipv4Addr::LOCALHOST, 0))
            .await
            .unwrap();
        let addr = listener.local_addr().unwrap();
        let server = tokio::spawn(async move {
            let _ = axum::serve(listener, app).await;
        });

        let endpoint = format!("http://{addr}/sign?token=endpoint-secret");
        let provider = HttpSigningProvider::new(endpoint)
            .unwrap()
            .with_bearer_token("bearer-secret");
        let provider_debug = format!("{provider:?}");
        let error = provider.sign(&request()).await.unwrap_err();
        let error_text = error.to_string();

        assert!(error_text.contains("HTTP 500"));
        assert!(!error_text.contains("secret-response-body-token"));
        assert!(!error_text.contains("endpoint-secret"));
        assert!(!error_text.contains("bearer-secret"));
        assert!(!provider_debug.contains("endpoint-secret"));
        assert!(!provider_debug.contains("bearer-secret"));
        assert!(provider_debug.contains("<redacted>"));
        server.abort();
    }

    #[test]
    fn native_signing_input_and_stub_are_stable() {
        let input = canonical_websocket_signing_input("123", "456", "1.0.15");
        assert_eq!(
            input,
            "live_id=1,aid=6383,version_code=180800,webcast_sdk_version=1.0.15,room_id=123,sub_room_id=,sub_channel_id=,did_rule=3,user_unique_id=456,device_platform=web,device_type=,ac=,identity=audience"
        );
        assert_eq!(websocket_x_ms_stub("123", "456", "1.0.15").len(), 32);
    }

    #[test]
    fn native_signing_matches_public_reference_vectors() {
        let stub = "704f436b2558b0d7a1c7e758527dd8f1";
        assert_eq!(
            sign_with_values(stub, 1, true, 63, 63).unwrap(),
            "6pt0VC0aRZDP7n07"
        );
        assert_eq!(
            sign_with_values(stub, 0, false, 0, 6).unwrap(),
            "fD+evFuzasjOC8Uu"
        );
    }

    #[test]
    fn native_signing_rejects_invalid_stub_and_has_expected_shape() {
        assert!(sign_with_values("not-a-stub", 1, false, 1, 1).is_err());
        let signature =
            sign_with_values("704f436b2558b0d7a1c7e758527dd8f1", 63, true, 12, 34).unwrap();
        assert_eq!(signature.len(), 16);
        assert!(signature
            .chars()
            .all(|character| { CUSTOM_BASE64_ALPHABET.contains(&(character as u8)) }));
        assert_eq!(
            sign_with_values("704f436b2558b0d7a1c7e758527dd8f1", 64, false, 12, 34,).unwrap(),
            sign_with_values("704f436b2558b0d7a1c7e758527dd8f1", 0, false, 12, 34,).unwrap()
        );
    }

    #[tokio::test]
    async fn native_provider_returns_signature_query_and_hides_no_secret() {
        let provider = NativeWebSocketSigningProvider::new().with_sdk_version("1.0.15");
        let signature = provider.sign(&request()).await.unwrap();
        assert_eq!(signature.query_params.len(), 1);
        assert_eq!(signature.query_params["signature"].len(), 16);
        assert!(signature.headers.is_empty());
        assert_eq!(provider.name(), "native");
        let debug = format!("{provider:?}");
        assert!(debug.contains("1.0.15"));
        assert!(!debug.contains(&signature.query_params["signature"]));

        let second = provider.sign(&request()).await.unwrap();
        assert_ne!(
            signature.query_params["signature"],
            second.query_params["signature"]
        );
    }
}
