//! Offline HTTP tests for the room-resolution adapter.

use axum::http::header::{COOKIE, REFERER, SET_COOKIE};
use axum::http::{HeaderMap, StatusCode};
use axum::response::IntoResponse;
use axum::routing::get;
use axum::Router;
use douyin_live_sdk::events::LiveStatus;
use douyin_live_sdk::room::{parse_room_reference, HttpRoomResolver, RoomResolver};
use std::net::SocketAddr;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use tokio::net::TcpListener;

async fn start_room_server() -> (SocketAddr, Arc<AtomicBool>, tokio::task::JoinHandle<()>) {
    let cookie_seen = Arc::new(AtomicBool::new(false));
    let state = cookie_seen.clone();
    let app = Router::new()
        .route(
            "/",
            get(|| async { ([(SET_COOKIE, "ttwid=warm-cookie; Path=/")], "ok") }),
        )
        .route(
            "/enter",
            get(move |headers: HeaderMap| {
                let state = state.clone();
                async move {
                    let cookie = headers
                        .get(COOKIE)
                        .and_then(|value| value.to_str().ok())
                        .unwrap_or_default();
                    state.store(cookie.contains("ttwid=warm-cookie"), Ordering::SeqCst);
                    let has_referer = headers
                        .get(REFERER)
                        .is_some_and(|value| value == "https://live.douyin.com/12345");
                    (
                        StatusCode::OK,
                        axum::Json(serde_json::json!({
                            "data": {
                                "data": [{
                                    "id_str": "7001",
                                    "title": "local synthetic room",
                                    "status": if has_referer { 2 } else { 3 }
                                }],
                                "user": {"id_str": "9001", "nickname": "local anchor"}
                            }
                        })),
                    )
                        .into_response()
                }
            }),
        );
    let listener = TcpListener::bind((std::net::Ipv4Addr::LOCALHOST, 0))
        .await
        .unwrap();
    let addr = listener.local_addr().unwrap();
    let task = tokio::spawn(async move {
        let _ = axum::serve(listener, app).await;
    });
    (addr, cookie_seen, task)
}

#[tokio::test]
async fn room_resolver_warms_cookie_and_sends_room_headers() {
    let (addr, cookie_seen, server) = start_room_server().await;
    let resolver =
        HttpRoomResolver::with_endpoints(format!("http://{addr}/"), format!("http://{addr}/enter"))
            .unwrap();
    let reference = parse_room_reference("https://live.douyin.com/12345").unwrap();
    let room = resolver.resolve(&reference).await.unwrap();

    assert!(cookie_seen.load(Ordering::SeqCst));
    assert_eq!(room.web_rid, "12345");
    assert_eq!(room.room_id.as_deref(), Some("7001"));
    assert_eq!(room.owner_uid.as_deref(), Some("9001"));
    assert_eq!(room.status, LiveStatus::Live);
    assert_eq!(room.status_field, "room.status");
    server.abort();
}
