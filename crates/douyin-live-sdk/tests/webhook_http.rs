//! Offline HTTP contract tests for the DyHub-compatible webhook adapter.

use douyin_live_sdk::command::RouterSettings;
use douyin_live_sdk::webhook::{serve, WebhookConfig, WebhookState};
use hmac::{Hmac, Mac};
use reqwest::header::{
    ACCESS_CONTROL_ALLOW_HEADERS, ACCESS_CONTROL_ALLOW_METHODS, ACCESS_CONTROL_ALLOW_ORIGIN,
};
use reqwest::{Client, Method, StatusCode};
use serde_json::Value;
use sha2::Sha256;
use std::net::SocketAddr;
use std::time::Duration;
use tokio::net::TcpListener;
use tokio::task::JoinHandle;

type HmacSha256 = Hmac<Sha256>;

const REQUEST_TIMEOUT: Duration = Duration::from_secs(5);

fn signature(secret: &str, raw_body: &[u8]) -> String {
    let mut mac = HmacSha256::new_from_slice(secret.as_bytes()).unwrap();
    mac.update(raw_body);
    format!("sha256={}", hex::encode(mac.finalize().into_bytes()))
}

fn client() -> Client {
    Client::builder()
        .no_proxy()
        .timeout(REQUEST_TIMEOUT)
        .build()
        .unwrap()
}

async fn start_webhook(config: WebhookConfig) -> (SocketAddr, JoinHandle<std::io::Result<()>>) {
    let listener = TcpListener::bind((std::net::Ipv4Addr::LOCALHOST, 0))
        .await
        .unwrap();
    let addr = listener.local_addr().unwrap();
    let state = WebhookState::new(config);
    let task = tokio::spawn(async move { serve(listener, state).await });
    (addr, task)
}

fn config(secret: &str, room_id: &str) -> WebhookConfig {
    WebhookConfig {
        dyhub_secret: Some(secret.to_string()),
        default_room_id: Some(room_id.to_string()),
        settings: RouterSettings {
            auto_approve_level: 5,
            auto_approve_enabled: true,
            ..Default::default()
        },
        ..Default::default()
    }
}

async fn post_raw(
    client: &Client,
    addr: SocketAddr,
    body: &'static [u8],
    signature_header: Option<&str>,
) -> reqwest::Response {
    let mut request = client
        .post(format!("http://{addr}/ingest/danmaku"))
        .header("content-type", "application/json")
        .body(body);
    if let Some(signature) = signature_header {
        request = request.header("X-DyHub-Signature", signature);
    }
    request.send().await.unwrap()
}

#[tokio::test]
async fn dyhub_hmac_routes_chat_and_rejects_tampering() {
    let secret = "integration-test-secret";
    let (addr, server) = start_webhook(config(secret, "room-100")).await;
    let client = client();
    let body = r#"{"type":"chat","data":{"content":"排队 晴天"},"user":{"nickname":"小明","fansClub":{"name":"星光","level":6}},"roomId":"room-100","ts":1700000000000}"#
        .as_bytes();
    let valid_signature = signature(secret, body);

    let tampered_body = r#"{"type":"chat","data":{"content":"排队 晴天 "},"user":{"nickname":"小明","fansClub":{"name":"星光","level":6}},"roomId":"room-100","ts":1700000000000}"#.as_bytes();
    let rejected = post_raw(&client, addr, tampered_body, Some(&valid_signature)).await;
    assert_eq!(rejected.status(), StatusCode::OK);
    let rejected_json: Value = rejected.json().await.unwrap();
    assert_eq!(rejected_json["ok"], false);
    assert_eq!(rejected_json["error"], "bad-signature");
    assert!(rejected_json.get("decision").is_none());

    let accepted = post_raw(&client, addr, body, Some(&valid_signature)).await;
    assert_eq!(accepted.status(), StatusCode::OK);
    assert_eq!(
        accepted.headers().get(ACCESS_CONTROL_ALLOW_ORIGIN).unwrap(),
        "*"
    );
    let accepted_json: Value = accepted.json().await.unwrap();
    assert_eq!(accepted_json["ok"], true);
    assert_eq!(accepted_json["decision"], "auto");
    assert_eq!(accepted_json["events"][0]["type"], "request_auto");
    assert_eq!(accepted_json["events"][0]["p"]["nick"], "小明");
    assert_eq!(accepted_json["events"][0]["p"]["badge"]["name"], "星光");
    assert_eq!(accepted_json["events"][0]["p"]["badge"]["level"], 6);
    assert_eq!(accepted_json["events"][0]["p"]["kind"], "song");
    assert_eq!(accepted_json["events"][0]["p"]["value"], "晴天");
    assert_eq!(accepted_json["events"][0]["p"]["source"], "dyhub");
    assert_eq!(accepted_json["events"][0]["p"]["ts"], 1_700_000_000_000_i64);

    let duplicate = post_raw(&client, addr, body, Some(&valid_signature)).await;
    let duplicate_json: Value = duplicate.json().await.unwrap();
    assert_eq!(duplicate_json["ok"], true);
    assert_eq!(duplicate_json["decision"], "duplicate");
    assert!(duplicate_json.get("events").is_none());

    let missing = post_raw(&client, addr, body, None).await;
    let missing_json: Value = missing.json().await.unwrap();
    assert_eq!(missing_json["ok"], false);
    assert_eq!(missing_json["error"], "bad-signature");

    server.abort();
}

#[tokio::test]
async fn oversized_webhook_body_is_rejected_before_json_parsing() {
    let (addr, server) = start_webhook(config("oversize-secret", "room-300")).await;
    let client = client();
    let oversized = vec![b'{'; 2 * 1024 * 1024 + 1];
    let response = client
        .post(format!("http://{addr}/ingest/danmaku"))
        .header("content-type", "application/json")
        .body(oversized)
        .send()
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::PAYLOAD_TOO_LARGE);
    let json: Value = response.json().await.unwrap();
    assert_eq!(json["ok"], false);
    assert_eq!(json["error"], "request-too-large");
    server.abort();
}

#[tokio::test]
async fn health_cors_and_non_chat_contract_are_exposed_over_http() {
    let secret = "health-secret-must-not-leak";
    let (addr, server) = start_webhook(config(secret, "room-200")).await;
    let client = client();

    let health = client
        .get(format!("http://{addr}/health"))
        .send()
        .await
        .unwrap();
    assert_eq!(health.status(), StatusCode::OK);
    assert_eq!(
        health.headers().get(ACCESS_CONTROL_ALLOW_ORIGIN).unwrap(),
        "*"
    );
    let health_bytes = health.bytes().await.unwrap();
    assert!(!String::from_utf8_lossy(&health_bytes).contains(secret));
    let health_json: Value = serde_json::from_slice(&health_bytes).unwrap();
    assert_eq!(health_json["ok"], true);
    assert_eq!(health_json["hmacConfigured"], true);
    assert_eq!(health_json["roomId"], "room-200");
    assert_eq!(health_json["service"], "douyin-live-sdk-webhook");

    let preflight = client
        .request(Method::OPTIONS, format!("http://{addr}/ingest/danmaku"))
        .header("origin", "https://example.invalid")
        .header("access-control-request-method", "POST")
        .send()
        .await
        .unwrap();
    assert_eq!(preflight.status(), StatusCode::NO_CONTENT);
    assert_eq!(
        preflight
            .headers()
            .get(ACCESS_CONTROL_ALLOW_METHODS)
            .unwrap(),
        "GET, POST, OPTIONS"
    );
    assert_eq!(
        preflight
            .headers()
            .get(ACCESS_CONTROL_ALLOW_HEADERS)
            .unwrap(),
        "content-type, x-dyhub-signature"
    );
    assert_eq!(
        preflight
            .headers()
            .get(ACCESS_CONTROL_ALLOW_ORIGIN)
            .unwrap(),
        "*"
    );

    let non_chat = br#"{"type":"like","data":{"count":1}}"#;
    let non_chat_signature = signature(secret, non_chat);
    let ignored = post_raw(&client, addr, non_chat, Some(&non_chat_signature)).await;
    let ignored_json: Value = ignored.json().await.unwrap();
    assert_eq!(ignored_json["ok"], true);
    assert_eq!(ignored_json["ignored"], true);
    assert!(ignored_json.get("decision").is_none());

    server.abort();
}
