//! Deterministic, in-process WebSocket server for SDK integration tests.
//!
//! The server binds to an ephemeral loopback port and runs one scripted
//! behaviour per accepted TCP connection. It never contacts the real platform.

use futures_util::{SinkExt, StreamExt};
use std::collections::VecDeque;
use std::io;
use std::net::SocketAddr;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use thiserror::Error;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::watch;
use tokio::task::{JoinHandle, JoinSet};
use tokio::time::{sleep_until, timeout, Instant};
use tokio_tungstenite::tungstenite::protocol::frame::coding::CloseCode;
use tokio_tungstenite::tungstenite::protocol::CloseFrame;
use tokio_tungstenite::tungstenite::Message;

const MAX_REJECT_REQUEST_BYTES: usize = 32 * 1024;

/// A complete script for the lifetime of a [`ScriptedServer`].
#[derive(Debug, Clone)]
pub struct ServerScript {
    connections: Vec<ConnectionScript>,
    unscripted: UnscriptedBehavior,
}

impl ServerScript {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn connection(mut self, connection: ConnectionScript) -> Self {
        self.connections.push(connection);
        self
    }

    pub fn push_connection(&mut self, connection: ConnectionScript) {
        self.connections.push(connection);
    }

    pub fn unscripted_behavior(mut self, behavior: UnscriptedBehavior) -> Self {
        self.unscripted = behavior;
        self
    }

    pub fn connections(&self) -> &[ConnectionScript] {
        &self.connections
    }
}

impl Default for ServerScript {
    fn default() -> Self {
        Self {
            connections: Vec::new(),
            unscripted: UnscriptedBehavior::Reject {
                status: 503,
                body: "unscripted test connection".to_string(),
            },
        }
    }
}

/// Behaviour for a connection after all configured connection scripts run out.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UnscriptedBehavior {
    /// Reject the WebSocket handshake with a plain HTTP response.
    Reject { status: u16, body: String },
    /// Complete the handshake and keep the socket open until the client closes.
    Idle,
}

/// Script for one TCP connection, indexed by accept order starting at zero.
#[derive(Debug, Clone)]
pub struct ConnectionScript {
    handshake: HandshakeBehavior,
    steps: Vec<ServerStep>,
}

impl ConnectionScript {
    pub fn accept() -> Self {
        Self {
            handshake: HandshakeBehavior::Accept,
            steps: Vec::new(),
        }
    }

    pub fn accept_with_steps(steps: impl Into<Vec<ServerStep>>) -> Self {
        Self {
            handshake: HandshakeBehavior::Accept,
            steps: steps.into(),
        }
    }

    pub fn reject(status: u16, body: impl Into<String>) -> Self {
        Self {
            handshake: HandshakeBehavior::Reject {
                status,
                body: body.into(),
            },
            steps: Vec::new(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum HandshakeBehavior {
    Accept,
    Reject { status: u16, body: String },
}

/// One deterministic server action. A script keeps the connection open after
/// its last step unless it contains [`ServerStep::Close`].
#[derive(Debug, Clone)]
pub enum ServerStep {
    Binary(Vec<u8>),
    Text(String),
    Ping(Vec<u8>),
    Pong(Vec<u8>),
    Delay(Duration),
    Close(CloseSpec),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CloseSpec {
    pub code: u16,
    pub reason: String,
}

impl CloseSpec {
    pub fn normal(reason: impl Into<String>) -> Self {
        Self {
            code: 1000,
            reason: reason.into(),
        }
    }

    pub fn new(code: u16, reason: impl Into<String>) -> Self {
        Self {
            code,
            reason: reason.into(),
        }
    }
}

/// A frame observed on the server side of a test connection.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Frame {
    Binary(Vec<u8>),
    Text(String),
    Ping(Vec<u8>),
    Pong(Vec<u8>),
    Close { code: Option<u16>, reason: String },
}

/// Observable lifecycle events. Events are appended in a single serialized
/// stream and can be awaited with [`ScriptedServer::wait_until`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ServerEvent {
    ConnectionOpened {
        connection: usize,
    },
    HandshakeAccepted {
        connection: usize,
    },
    HandshakeRejected {
        connection: usize,
        status: u16,
        request_head: String,
    },
    HandshakeFailed {
        connection: usize,
        error: String,
    },
    FrameSent {
        connection: usize,
        frame: Frame,
    },
    FrameReceived {
        connection: usize,
        frame: Frame,
    },
    ConnectionClosed {
        connection: usize,
        reason: String,
    },
    ServerError {
        message: String,
    },
}

#[derive(Debug, Error)]
pub enum WaitError {
    #[error("timed out after {0:?} waiting for scripted server event")]
    Timeout(Duration),
    #[error("scripted server event channel closed")]
    Closed,
}

#[derive(Debug)]
struct SharedState {
    events: Mutex<Vec<ServerEvent>>,
    version: AtomicU64,
    changed: watch::Sender<u64>,
}

impl SharedState {
    fn new() -> Self {
        let (changed, _) = watch::channel(0);
        Self {
            events: Mutex::new(Vec::new()),
            version: AtomicU64::new(0),
            changed,
        }
    }

    fn record(&self, event: ServerEvent) {
        self.events
            .lock()
            .expect("scripted server event lock poisoned")
            .push(event);
        let version = self
            .version
            .fetch_add(1, Ordering::AcqRel)
            .saturating_add(1);
        let _ = self.changed.send(version);
    }

    fn snapshot(&self) -> Vec<ServerEvent> {
        self.events
            .lock()
            .expect("scripted server event lock poisoned")
            .clone()
    }
}

/// Running scripted server bound to an ephemeral loopback port.
pub struct ScriptedServer {
    addr: SocketAddr,
    state: Arc<SharedState>,
    stop: watch::Sender<bool>,
    task: Mutex<Option<JoinHandle<()>>>,
}

impl ScriptedServer {
    /// Start a server with a fixed, connection-indexed script.
    pub async fn start(script: ServerScript) -> io::Result<Self> {
        let listener = TcpListener::bind((std::net::Ipv4Addr::LOCALHOST, 0)).await?;
        let addr = listener.local_addr()?;
        let state = Arc::new(SharedState::new());
        let (stop, mut stop_rx) = watch::channel(false);
        let task_state = state.clone();

        let task = tokio::spawn(async move {
            let mut tasks = JoinSet::new();
            let mut connection_index = 0_usize;
            let mut scripts = script.connections.into_iter();
            let unscripted = script.unscripted;

            loop {
                tokio::select! {
                    changed = stop_rx.changed() => {
                        if changed.is_err() || *stop_rx.borrow() {
                            break;
                        }
                    }
                    accepted = listener.accept() => {
                        match accepted {
                            Ok((stream, peer)) => {
                                let index = connection_index;
                                connection_index = connection_index.saturating_add(1);
                                let connection_script = scripts.next().unwrap_or_else(|| {
                                    match &unscripted {
                                        UnscriptedBehavior::Reject { status, body } => {
                                            ConnectionScript::reject(*status, body.clone())
                                        }
                                        UnscriptedBehavior::Idle => ConnectionScript::accept(),
                                    }
                                });
                                task_state.record(ServerEvent::ConnectionOpened { connection: index });
                                let connection_state = task_state.clone();
                                let connection_stop = stop_rx.clone();
                                tasks.spawn(async move {
                                    handle_connection(
                                        index,
                                        peer,
                                        stream,
                                        connection_script,
                                        connection_state,
                                        connection_stop,
                                    )
                                    .await;
                                });
                            }
                            Err(error) => {
                                task_state.record(ServerEvent::ServerError {
                                    message: format!("accept failed: {error}"),
                                });
                            }
                        }
                    }
                    Some(result) = tasks.join_next(), if !tasks.is_empty() => {
                        if let Err(error) = result {
                            if !error.is_cancelled() {
                                task_state.record(ServerEvent::ServerError {
                                    message: format!("connection task failed: {error}"),
                                });
                            }
                        }
                    }
                }
            }

            tasks.abort_all();
            while tasks.join_next().await.is_some() {}
        });

        Ok(Self {
            addr,
            state,
            stop,
            task: Mutex::new(Some(task)),
        })
    }

    pub fn addr(&self) -> SocketAddr {
        self.addr
    }

    /// WebSocket URL for clients such as `tokio_tungstenite::connect_async`.
    pub fn url(&self) -> String {
        format!("ws://{}/", self.addr)
    }

    pub fn events(&self) -> Vec<ServerEvent> {
        self.state.snapshot()
    }

    pub fn received_frames(&self, connection: usize) -> Vec<Frame> {
        self.events()
            .into_iter()
            .filter_map(|event| match event {
                ServerEvent::FrameReceived {
                    connection: event_connection,
                    frame,
                } if event_connection == connection => Some(frame),
                _ => None,
            })
            .collect()
    }

    pub fn sent_frames(&self, connection: usize) -> Vec<Frame> {
        self.events()
            .into_iter()
            .filter_map(|event| match event {
                ServerEvent::FrameSent {
                    connection: event_connection,
                    frame,
                } if event_connection == connection => Some(frame),
                _ => None,
            })
            .collect()
    }

    /// Wait until `extract` returns a value. The closure is rerun after every
    /// event, so there is no lost-wakeup window between checking and waiting.
    pub async fn wait_until<T, F>(&self, duration: Duration, mut extract: F) -> Result<T, WaitError>
    where
        F: FnMut(&[ServerEvent]) -> Option<T>,
    {
        let deadline = Instant::now() + duration;
        let mut changed = self.state.changed.subscribe();
        loop {
            let events = self.state.snapshot();
            if let Some(value) = extract(&events) {
                return Ok(value);
            }
            let remaining = deadline.saturating_duration_since(Instant::now());
            if remaining.is_zero() {
                return Err(WaitError::Timeout(duration));
            }
            match timeout(remaining, changed.changed()).await {
                Ok(Ok(_)) => {}
                Ok(Err(_)) => return Err(WaitError::Closed),
                Err(_) => return Err(WaitError::Timeout(duration)),
            }
        }
    }

    pub async fn wait_for_connections(
        &self,
        count: usize,
        duration: Duration,
    ) -> Result<(), WaitError> {
        self.wait_until(duration, |events| {
            let actual = events
                .iter()
                .filter(|event| matches!(event, ServerEvent::ConnectionOpened { .. }))
                .count();
            (actual >= count).then_some(())
        })
        .await
    }

    pub async fn wait_for_received_frames(
        &self,
        connection: usize,
        count: usize,
        duration: Duration,
    ) -> Result<Vec<Frame>, WaitError> {
        self.wait_until(duration, |events| {
            let frames = events
                .iter()
                .filter_map(|event| match event {
                    ServerEvent::FrameReceived {
                        connection: event_connection,
                        frame,
                    } if *event_connection == connection => Some(frame.clone()),
                    _ => None,
                })
                .collect::<Vec<_>>();
            (frames.len() >= count).then_some(frames)
        })
        .await
    }

    /// Signal the accept loop and all live connections to stop, then wait for
    /// the background task to exit. Safe to call more than once.
    pub async fn shutdown(&self) {
        let _ = self.stop.send(true);
        let task = self
            .task
            .lock()
            .expect("scripted server task lock poisoned")
            .take();
        if let Some(task) = task {
            let _ = task.await;
        }
    }
}

impl Drop for ScriptedServer {
    fn drop(&mut self) {
        let _ = self.stop.send(true);
    }
}

async fn handle_connection(
    connection: usize,
    peer: SocketAddr,
    mut stream: TcpStream,
    script: ConnectionScript,
    state: Arc<SharedState>,
    mut stop: watch::Receiver<bool>,
) {
    if let HandshakeBehavior::Reject { status, body } = script.handshake {
        let request_head = match read_request_head(&mut stream).await {
            Ok(request) => request,
            Err(error) => {
                state.record(ServerEvent::HandshakeFailed {
                    connection,
                    error: format!("reading rejected request from {peer}: {error}"),
                });
                state.record(ServerEvent::ConnectionClosed {
                    connection,
                    reason: "rejected request read failed".to_string(),
                });
                return;
            }
        };
        if !(100..=999).contains(&status) {
            state.record(ServerEvent::ServerError {
                message: format!("invalid HTTP reject status {status}"),
            });
            return;
        }
        let response = format!(
            "HTTP/1.1 {status} Rejected\r\nConnection: close\r\nContent-Type: text/plain; charset=utf-8\r\nContent-Length: {}\r\n\r\n{body}",
            body.len()
        );
        let write_result = timeout(Duration::from_secs(5), async {
            stream.write_all(response.as_bytes()).await?;
            stream.shutdown().await
        })
        .await;
        match write_result {
            Ok(Ok(())) => {
                state.record(ServerEvent::HandshakeRejected {
                    connection,
                    status,
                    request_head,
                });
            }
            Ok(Err(error)) => {
                state.record(ServerEvent::HandshakeFailed {
                    connection,
                    error: format!("writing reject response to {peer}: {error}"),
                });
            }
            Err(_) => {
                state.record(ServerEvent::HandshakeFailed {
                    connection,
                    error: format!("writing reject response to {peer} timed out"),
                });
            }
        }
        state.record(ServerEvent::ConnectionClosed {
            connection,
            reason: "handshake rejected".to_string(),
        });
        return;
    }

    let websocket = match timeout(
        Duration::from_secs(5),
        tokio_tungstenite::accept_async(stream),
    )
    .await
    {
        Ok(Ok(websocket)) => websocket,
        Ok(Err(error)) => {
            state.record(ServerEvent::HandshakeFailed {
                connection,
                error: error.to_string(),
            });
            state.record(ServerEvent::ConnectionClosed {
                connection,
                reason: "handshake failed".to_string(),
            });
            return;
        }
        Err(_) => {
            state.record(ServerEvent::HandshakeFailed {
                connection,
                error: "handshake timed out".to_string(),
            });
            state.record(ServerEvent::ConnectionClosed {
                connection,
                reason: "handshake timed out".to_string(),
            });
            return;
        }
    };
    state.record(ServerEvent::HandshakeAccepted { connection });

    let (mut writer, mut reader) = websocket.split();
    let mut steps = VecDeque::from(script.steps);
    let mut deadline: Option<Instant> = None;

    loop {
        while deadline.is_none() {
            let Some(step) = steps.pop_front() else {
                break;
            };
            match step {
                ServerStep::Delay(delay) => {
                    deadline = Some(Instant::now() + delay);
                    break;
                }
                ServerStep::Binary(bytes) => {
                    if let Err(error) = writer.send(Message::Binary(bytes.clone())).await {
                        close_with_error(
                            connection,
                            &state,
                            format!("send binary failed: {error}"),
                        );
                        return;
                    }
                    state.record(ServerEvent::FrameSent {
                        connection,
                        frame: Frame::Binary(bytes),
                    });
                }
                ServerStep::Text(text) => {
                    if let Err(error) = writer.send(Message::Text(text.clone())).await {
                        close_with_error(connection, &state, format!("send text failed: {error}"));
                        return;
                    }
                    state.record(ServerEvent::FrameSent {
                        connection,
                        frame: Frame::Text(text),
                    });
                }
                ServerStep::Ping(bytes) => {
                    if let Err(error) = writer.send(Message::Ping(bytes.clone())).await {
                        close_with_error(connection, &state, format!("send ping failed: {error}"));
                        return;
                    }
                    state.record(ServerEvent::FrameSent {
                        connection,
                        frame: Frame::Ping(bytes),
                    });
                }
                ServerStep::Pong(bytes) => {
                    if let Err(error) = writer.send(Message::Pong(bytes.clone())).await {
                        close_with_error(connection, &state, format!("send pong failed: {error}"));
                        return;
                    }
                    state.record(ServerEvent::FrameSent {
                        connection,
                        frame: Frame::Pong(bytes),
                    });
                }
                ServerStep::Close(spec) => {
                    let frame = Frame::Close {
                        code: Some(spec.code),
                        reason: spec.reason.clone(),
                    };
                    let close = CloseFrame {
                        code: CloseCode::from(spec.code),
                        reason: spec.reason.into(),
                    };
                    if let Err(error) = writer.send(Message::Close(Some(close))).await {
                        close_with_error(connection, &state, format!("send close failed: {error}"));
                        return;
                    }
                    state.record(ServerEvent::FrameSent { connection, frame });
                    state.record(ServerEvent::ConnectionClosed {
                        connection,
                        reason: "scripted close".to_string(),
                    });
                    return;
                }
            }
        }

        tokio::select! {
            changed = stop.changed() => {
                if changed.is_err() || *stop.borrow() {
                    state.record(ServerEvent::ConnectionClosed {
                        connection,
                        reason: "server stopped".to_string(),
                    });
                    return;
                }
            }
            _ = async { if let Some(at) = deadline { sleep_until(at).await } }, if deadline.is_some() => {
                deadline = None;
            }
            incoming = reader.next() => {
                match incoming {
                    Some(Ok(message)) => {
                        if let Some(frame) = record_incoming(connection, &state, message) {
                            if matches!(frame, Frame::Close { .. }) {
                                state.record(ServerEvent::ConnectionClosed {
                                    connection,
                                    reason: "client closed".to_string(),
                                });
                                return;
                            }
                        }
                    }
                    Some(Err(error)) => {
                        close_with_error(connection, &state, format!("receive failed: {error}"));
                        return;
                    }
                    None => {
                        state.record(ServerEvent::ConnectionClosed {
                            connection,
                            reason: "client disconnected".to_string(),
                        });
                        return;
                    }
                }
            }
        }
    }
}

fn record_incoming(connection: usize, state: &SharedState, message: Message) -> Option<Frame> {
    let frame = match message {
        Message::Binary(bytes) => Frame::Binary(bytes.to_vec()),
        Message::Text(text) => Frame::Text(text.to_string()),
        Message::Ping(bytes) => Frame::Ping(bytes.to_vec()),
        Message::Pong(bytes) => Frame::Pong(bytes.to_vec()),
        Message::Close(frame) => Frame::Close {
            code: frame.as_ref().map(|frame| u16::from(frame.code)),
            reason: frame
                .as_ref()
                .map(|frame| frame.reason.to_string())
                .unwrap_or_default(),
        },
        Message::Frame(_) => return None,
    };
    state.record(ServerEvent::FrameReceived {
        connection,
        frame: frame.clone(),
    });
    Some(frame)
}

fn close_with_error(connection: usize, state: &SharedState, reason: String) {
    state.record(ServerEvent::ServerError {
        message: format!("connection {connection}: {reason}"),
    });
    state.record(ServerEvent::ConnectionClosed { connection, reason });
}

async fn read_request_head(stream: &mut TcpStream) -> io::Result<String> {
    let mut request = Vec::new();
    let mut chunk = [0_u8; 1024];
    loop {
        if request.len() > MAX_REJECT_REQUEST_BYTES {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "HTTP request head exceeded 32 KiB",
            ));
        }
        let read = timeout(Duration::from_secs(5), stream.read(&mut chunk))
            .await
            .map_err(|_| io::Error::new(io::ErrorKind::TimedOut, "request head timed out"))??;
        if read == 0 {
            break;
        }
        request.extend_from_slice(&chunk[..read]);
        if request.windows(4).any(|window| window == b"\r\n\r\n") {
            break;
        }
    }
    String::from_utf8(request).map_err(|error| io::Error::new(io::ErrorKind::InvalidData, error))
}

#[cfg(test)]
mod tests {
    use super::*;
    use tokio_tungstenite::connect_async;

    #[tokio::test]
    async fn sends_scripted_frames_and_records_client_frames() {
        let script = ServerScript::new().connection(ConnectionScript::accept_with_steps(vec![
            ServerStep::Text("hello".to_string()),
            ServerStep::Delay(Duration::from_millis(10)),
            ServerStep::Close(CloseSpec::normal("done")),
        ]));
        let server = ScriptedServer::start(script).await.unwrap();
        let (mut client, _) = connect_async(server.url()).await.unwrap();
        client.send(Message::Binary(vec![1, 2, 3])).await.unwrap();

        let first = client.next().await.unwrap().unwrap();
        assert_eq!(first, Message::Text("hello".to_string()));
        let frames = server
            .wait_for_received_frames(0, 1, Duration::from_secs(2))
            .await
            .unwrap();
        assert_eq!(frames, vec![Frame::Binary(vec![1, 2, 3])]);
        assert!(matches!(client.next().await, Some(Ok(Message::Close(_)))));
        server.shutdown().await;
    }

    #[tokio::test]
    async fn rejects_first_connection_and_accepts_reconnect() {
        let script = ServerScript::new()
            .connection(ConnectionScript::reject(503, "try again"))
            .connection(ConnectionScript::accept_with_steps(vec![
                ServerStep::Binary(vec![9, 8]),
            ]));
        let server = ScriptedServer::start(script).await.unwrap();

        let first = connect_async(server.url()).await;
        assert!(first.is_err());
        let (mut second, _) = connect_async(server.url()).await.unwrap();
        assert_eq!(
            second.next().await.unwrap().unwrap(),
            Message::Binary(vec![9, 8])
        );

        server
            .wait_for_connections(2, Duration::from_secs(2))
            .await
            .unwrap();
        let events = server.events();
        assert!(events.iter().any(|event| matches!(
            event,
            ServerEvent::HandshakeRejected {
                connection: 0,
                status: 503,
                request_head
            } if request_head.starts_with("GET / HTTP/1.1")
        )));
        server.shutdown().await;
    }

    #[tokio::test]
    async fn ping_and_pong_are_recorded() {
        let script = ServerScript::new().connection(ConnectionScript::accept_with_steps(vec![
            ServerStep::Ping(vec![4, 5]),
            ServerStep::Delay(Duration::from_millis(100)),
        ]));
        let server = ScriptedServer::start(script).await.unwrap();
        let (mut client, _) = connect_async(server.url()).await.unwrap();
        assert_eq!(
            client.next().await.unwrap().unwrap(),
            Message::Ping(vec![4, 5])
        );
        client.send(Message::Pong(vec![6, 7])).await.unwrap();
        let frames = server
            .wait_for_received_frames(0, 1, Duration::from_secs(2))
            .await
            .unwrap();
        assert_eq!(frames[0], Frame::Pong(vec![6, 7]));
        server.shutdown().await;
    }
}
