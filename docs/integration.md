# 对接 douyin-live-sdk

本文是下游主播助手、点歌机或服务进程接入原生 Rust SDK 的操作说明。SDK 负责抖音直播房间解析、WebSocket 会话、Protobuf/gzip 解码、ACK、心跳、重连、去重、有界队列和事件标准化。业务应用负责消费事件、识别点歌指令、持久化状态和执行后续动作。

## 1. 选择接入方式

| 场景 | 推荐方式 | 适用对象 |
|---|---|---|
| 先观察线上事件 | CLI `watch` | 运维、调试、人工核对昵称和灯牌 |
| 独立桌面或服务进程 | Rust `douyin-live-sdk` crate | Windows、macOS、Linux 原生应用 |
| 继续复用原项目的 HTTP 输入契约 | CLI `webhook-server` 或 `webhook` 模块 | DyHub、油猴脚本、已有点歌业务 |
| 离线协议回归 | `decode-frame` 和 `douyin-live-testkit` | CI、协议变更、故障复现 |

只有 `EventKind::Chat` 会被点歌路由消费。Member、FansClub、Gift、Banner、榜单、统计等事件可以展示或记录，但不会自动生成点歌请求。

## 2. CLI 快速接入

### 2.1 构建

```powershell
cd <sdk-repository>
cargo build --workspace --release
```

构建产物位于 `target\release\douyin-live-cli.exe`。生产环境建议把该文件和版本信息一起归档，不要把 `target` 目录提交到 Git。

### 2.2 直接监听

```powershell
$env:HTTP_PROXY = ""
$env:HTTPS_PROXY = ""
$env:ALL_PROXY = ""

.\target\release\douyin-live-cli.exe watch `
  --room-id <内部房间ID> `
  --user-unique-id <调用方ID> `
  --native-signature
```

`--room-id` 是 WebSocket 使用的内部房间 ID。抖音网页 URL 里的数字可能是 web rid，两者不一定相同。可以先解析网页房间

```powershell
.\target\release\douyin-live-cli.exe resolve `
  "https://www.douyin.com/follow/live/<web-rid>"
```

标准输出是 NDJSON，每行一个 `EventEnvelope`。日志和会话报告写到 stderr。收到 Ctrl+C 后，进程会请求优雅停止。

### 2.3 自动 ttwid

不提供 `--ttwid` 时，CLI 会使用禁用代理的 HTTP 客户端直连 `https://live.douyin.com/`，读取服务器返回的 `Set-Cookie: ttwid=...`，然后将它用于 WebSocket 握手。SDK 不随机生成 ttwid。服务器没有返回有效 Cookie、HTTP 状态异常或网络失败时，命令会明确报错并退出。

可以用环境变量提供短期凭据

```powershell
$env:DOUYIN_TTWID = "<短期ttwid>"
$env:DOUYIN_COOKIE = "sessionid=<短期值>"
```

`--no-auto-ttwid` 只适合本地 mock。真实平台连接不应和 `--allow-unsigned` 一起使用。

### 2.4 输出示例

下面是字段形状示例，内容使用占位值

```json
{"id":"<room>:<timestamp>:<sequence>","roomId":"<room>","timestamp":0,"receivedAt":0,"kind":{"type":"chat","user":{"id":"<user-id>","nickname":"<完整昵称>","fansClub":{"name":"<灯牌名称>","level":8,"status":1,"anchorId":"<anchor-id>"}},"content":"排队 周杰伦 稻香"}}
```

常用字段如下

- `kind.type=chat` 表示聊天弹幕
- `kind.user.id` 是平台用户 ID
- `kind.user.nickname` 是完整昵称，SDK 不按展示宽度截断
- `kind.user.fansClub` 可能为空。存在时包含名称、等级、状态和主播 ID
- `kind.content` 保留平台文本。平台表情通常以 `[表情名]` 占位符出现
- `kind.type=fans_club` 表示粉丝团相关消息
- `kind.type=member` 表示进入或成员互动消息
- `kind.type=gift` 表示礼物消息
- `kind.type=room_stats`、`room_user_seq` 表示房间统计或在线序列
- `kind.type=room_rank`、`ranklist_hour_entrance` 表示榜单相关消息
- `kind.type=live_status` 表示连接状态变化
- `kind.type=known_opaque` 表示参考协议中已知但当前只保留摘要的 method
- `kind.type=unknown` 只表示参考清单之外的新 method
- `kind.type=protocol_error` 表示帧或消息无法解码，连接仍会按策略处理

### 2.5 监听时过滤点歌输入

PowerShell 示例

```powershell
.\target\release\douyin-live-cli.exe watch `
  --room-id <内部房间ID> `
  --user-unique-id <调用方ID> `
  --native-signature |
  ForEach-Object {
    $event = $_ | ConvertFrom-Json
    if ($event.kind.type -eq "chat") {
      $event | ConvertTo-Json -Compress
    }
  }
```

下游应用应该优先使用事件类型判断，不要通过是否存在 `content` 猜测消息类别。

## 3. Rust 原生 API

### 3.1 Cargo 依赖

```toml
[dependencies]
douyin-live-sdk = { git = "https://github.com/Ling-OuO/douyin-live-sdk", rev = "<pinned-commit>" }
tokio = { version = "1", features = ["macros", "rt-multi-thread", "signal", "sync", "time"] }
```

### 3.2 最小会话

```rust
use std::sync::Arc;
use std::time::Duration;
use douyin_live_sdk::credentials::{Credentials, DEFAULT_LIVE_HOMEPAGE};
use douyin_live_sdk::events::EventKind;
use douyin_live_sdk::session::{Session, SessionConfig};
use douyin_live_sdk::signing::NativeWebSocketSigningProvider;
use tokio::sync::watch;

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let signer = Arc::new(NativeWebSocketSigningProvider::new());
    let mut config = SessionConfig::new("<内部房间ID>", "<调用方ID>", signer);

    // 不设置 ttwid 时从 live.douyin.com 获取服务器签发的 Cookie。
    config
        .credentials
        .ensure_ttwid(DEFAULT_LIVE_HOMEPAGE, Duration::from_secs(12))
        .await?;

    let (session, mut events) = Session::new(config);
    let (stop_tx, stop_rx) = watch::channel(false);
    let run_task = tokio::spawn(async move { session.run(stop_rx).await });

    while let Some(event) = events.recv().await {
        match event.kind {
            EventKind::Chat { user, content, .. } => {
                let badge = user.fans_club.as_ref().map(|club| {
                    format!("{} Lv{}", club.name, club.level)
                });
                println!("{} {:?}: {}", user.nickname, badge, content);
            }
            EventKind::LiveStatus { status, reason, .. } => {
                eprintln!("status={status:?} reason={reason}");
            }
            _ => {}
        }
    }

    let _ = stop_tx.send(true);
    let report = run_task.await??;
    eprintln!("outcome={:?} metrics={:?}", report.outcome, report.metrics);
    Ok(())
}
```

实际项目也可以把返回类型替换为自己的错误类型，或直接使用 `SessionError`。`Session::new` 返回会话和有界事件接收器。`Session::run` 负责连接循环，应用只需消费 `EventReceiver` 并在退出时通过 `watch::Sender<bool>` 发送 `true`。

### 3.3 事件和点歌路由

把标准 Chat 事件转换为原项目点歌输入时使用 `NormalizedDanmaku::from_event`

```rust
use douyin_live_sdk::command::{parse_command, DanmakuRouter, NormalizedDanmaku};

if let Some(input) = NormalizedDanmaku::from_event(&event) {
    if let Some(command) = parse_command(&input.text) {
        println!("kind={:?} value={}", command.kind, command.value);
    }
}
```

支持的指令形式包括 `排队 歌名`、`排 歌名` 和 `排队 歌名 盲盒`。`strip_emoji_placeholders` 会移除形如 `[表情名]` 的占位符后再做匹配。

`DanmakuRouter` 保留原项目的关键行为

- 3 秒内同一昵称和同一指令去重
- 粉丝灯牌达到 `auto_approve_level` 时生成 `request_auto`
- 普通请求生成 `request_in`
- 支持房间限制、锁定、队列上限、每人上限和重复歌策略
- `DuplicatePolicy` 支持 `allow`、`reject` 和 `notify`

业务应用应把 `RouteResult.events` 交给现有状态机。SDK 不直接修改歌单、OBS 或播放状态。

## 4. Webhook 兼容接入

### 4.1 启动服务

```powershell
$env:DYHUB_WEBHOOK_SECRET = "<短期共享密钥>"
.\target\release\douyin-live-cli.exe webhook-server `
  --bind 127.0.0.1:8787 `
  --room-id <允许的房间ID>
```

端点如下

- `POST /ingest/danmaku`
- `GET /health`
- `OPTIONS /ingest/danmaku`

DyHub 请求必须携带 `X-DyHub-Signature`。签名格式是 `sha256=<HMAC-SHA256十六进制值>`，输入是收到的原始请求体字节。比较使用常量时间逻辑。

### 4.2 DyHub 输入

```json
{
  "type": "chat",
  "roomId": "<room-id>",
  "user": {
    "nickname": "<完整昵称>",
    "fansClub": {
      "name": "<灯牌名称>",
      "level": 8
    }
  },
  "data": {
    "content": "排队 稻香"
  },
  "ts": 0
}
```

原项目契约使用 `data.content`。非 `chat` 输入会返回 `ignored=true`。去除表情占位符后为空的聊天也会忽略。

油猴或其他输入可以显式声明来源

```json
{
  "source": "userscript",
  "roomId": "<room-id>",
  "nick": "<完整昵称>",
  "badge": {"name": "<灯牌名称>", "level": 8},
  "text": "排队 稻香",
  "ts": 0
}
```

### 4.3 响应和健康检查

成功路由响应包含 `ok`、`decision` 和可选的 `events`

```json
{
  "ok": true,
  "decision": "auto",
  "events": [
    {
      "type": "request_auto",
      "p": {
        "requestId": "r...",
        "nick": "<完整昵称>",
        "badge": {"name": "<灯牌名称>", "level": 8},
        "kind": "song",
        "value": "稻香",
        "source": "dyhub",
        "ts": 0
      }
    }
  ]
}
```

`decision` 可能是 `auto`、`pending`、`ignored`、`duplicate`、`room-not-allowed`、`locked`、`per-user-cap` 或 `duplicate-song`。`GET /health` 会返回 HMAC 是否配置、最近事件时间、各类决策计数和房间配置，不返回 secret。

## 5. 运行和可靠性约定

- 使用 `--native-signature` 或 `NativeWebSocketSigningProvider` 时不需要 Node.js、Python、Chromium 或外部 JS 解释器。
- 默认使用应用层 binary 心跳，默认间隔 10 秒。`HeartbeatMode::WebSocketPing` 仅在对端明确要求时启用。
- 收到 `needAck=true` 时会按原始 `logId` 和 `internalExt` 自动发送 ACK。
- WebSocket 断开、握手失败和空闲超时会按 `ReconnectPolicy` 重连。收到 `WebcastControlMessage.status == 3` 时输出 `live_status=ended` 并停止重连。
- 事件队列是有界的。消费速度不足时会丢弃新事件并递增 `queue_dropped`，应用必须监控 `SessionReport.metrics`。
- 解码器限制单帧 2 MiB、解压后 8 MiB。超限、坏 gzip 和坏 Protobuf 会产生 `protocol_error`，不会把异常数据当成聊天。
- SDK 保留平台表情占位符，不内置表情图片下载和渲染。下游可以按自己的表情字典转换。
- `room.status=2` 映射为直播中，`room.status=4` 映射为已结束。冲突的顶层 `room_status` 只保留原值并标为 `unknown`。

## 6. 凭据、代理和日志安全

- 真实直播测试必须取得房间所有者或运营方授权，并遵守平台规则。
- ttwid、Cookie、签名和 signer token 不应写入仓库、脚本或公共日志。SDK 的 `Debug` 实现只输出字段名和脱敏标记。
- HTTP 房间解析和自动 ttwid 获取使用 no-proxy 客户端。WebSocket 连接使用目标 `wss://` 地址直连，不依赖 Node 或浏览器代理。
- 若部署环境设置了全局代理变量，启动脚本可以显式清空 `HTTP_PROXY`、`HTTPS_PROXY` 和 `ALL_PROXY`，并在网络层确认实际出站路径。
- `--allow-unsigned` 只用于本地模拟。平台连接没有签名时不要把握手失败解释为协议已兼容。

## 7. 升级和验收

升级 SDK 后至少运行以下门禁

```powershell
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace --all-targets
cargo build --workspace --release
```

建议在业务应用中固定 SDK Git commit，并在发布包中记录 Rust 版本、目标平台、启用的签名 Provider、事件计数和测试命令。不要把一次短时真实连接当作长期兼容性证明。平台接口、签名和消息字段变化时，先增加脱敏 fixture 或 mock 回归，再更新事件映射。

## 8. 当前边界

当前版本已覆盖 Chat、FansClub、Member、Banner、RoomStats、RoomUserSeq、小时榜入口、房间榜、Like、Social、Gift、GiftSort、RoomDataSync、LowPcuGuide、LowPcuGuideChat、ResidentGuest 和 RoomCommentTopic。参考协议中暂未建立字段模型的一级 method 会输出 `known_opaque` 摘要，参考清单之外的新 method 会输出 `unknown`。

文档不会把 synthetic fixture、短时真实连接或单平台观测写成完整平台兼容性结论。真实连接、性能对比和平台字段变化请以 `docs/real-world-verification.md`、`docs/test-report.md` 和 `docs/protocol-matrix.md` 为准。
