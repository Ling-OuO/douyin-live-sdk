# 原生抖音直播弹幕 SDK 架构调研与设计

> 状态：Phase 0/Phase 1 架构基线与已实现边界  
> 日期：2026-12-29  
> 证据范围：三份固定提交源码审计报告及本仓库当前 Rust 代码  
> 结论边界：本文区分“已从源码确认的事实”“架构设计决策”和“仍需继续实机验证的假设”。2026-12-29 已增加一次授权房间短测，但不代表长期或全量平台兼容性已经通过验证。

## 1. 目标与非目标

### 1.1 目标

为 `zhouzhou-radio-pig` 提供独立、可跨平台构建的 Rust 原生采集内核，最终替代其运行时对 DyHub、Node.js、Chrome/Chromium 和外部 JavaScript 签名脚本的强制依赖。

内核应覆盖：

1. 房间引用解析、直播状态查询和身份字段区分。
2. 会话凭据、请求头、连接 URL 与签名 Provider 的边界。
3. 原生 WebSocket、连接超时、心跳、ACK、空闲检测和重连。
4. Protobuf 帧解码、gzip 严格解压、未知消息与损坏消息分类。
5. Chat（含标准化 User）、FansClub、LiveStatus 等稳定事件。
6. 有界队列、去重、背压和可观测指标。
7. CLI JSON 输出、DyHub Webhook 兼容层和原项目弹幕路由规则。
8. 不依赖真实平台的协议、故障注入和 Webhook 自动化测试。

### 1.2 非目标

- 本阶段不开发 GUI。
- 不修改 `zhouzhou-radio-pig` 的歌单、OBS 叠层、自动开播状态机或现有热键。
- 不实现音乐播放、录制或其他直播平台。
- 不捆绑、复制或动态执行未经授权的混淆签名脚本。
- 不把模拟 WebSocket、构造帧或本地回环测试声称为真实抖音连接结果。

## 2. 证据等级与约束

### 2.1 证据等级

| 等级 | 含义 | 示例 |
|---|---|---|
| E1 | 固定提交源码可直接确认 | `PushFrame` 字段编号、`Response.need_ack`、DyHub HMAC 格式 |
| E2 | 多个独立源码实现一致，但未由真实帧复核 | ACK 使用原帧 `logId` 与 `internalExt`；应用层 binary `hb` 较常见 |
| E3 | 源码之间存在冲突或仅有作者观察 | 心跳是否走 WS PING、`room_status` 的 0/2 语义、ACK 头来源 |
| E4 | 尚无证据 | 当前日期签名是否有效、匿名/登录态事件完整性、真实性能 |

E3/E4 项不得在实现或文档中降格为既定事实。所有真实连接、真实帧和性能结论都必须保留测试环境、账号授权和原始证据。

2026-12-29 授权房间短测补充：真实握手收到 33 帧、26 条消息；binary `PushFrame(hb)` 发送 8 次，基于 `Response.internal_ext` 的 ACK 发送 25 次，连接持续接收帧且无畸形消息。该次测试未保存原始帧，不能替代字节级字段回归或长期稳定性验证。

### 2.2 固定审计基线

| 参考对象 | 固定 Commit | 审计报告 |
|---|---|---|
| `xinyuzjj/junlive` | `4ebe16dd5e3c78014d6006dda4b8b89177511852` | [audit-junlive-webfetcher.md](research/audit-junlive-webfetcher.md) |
| `saermart/DouyinLiveWebFetcher` | `40a904bdb0561a5a9c958a95634a29681cc4fbf4` | [audit-junlive-webfetcher.md](research/audit-junlive-webfetcher.md) |
| `ymstar/dyhub` | `441276b6cd11262092c1a31868566c8fa4c74a23` | [audit-dyhub.md](research/audit-dyhub.md) |
| `jwwsjlm/douyinLive` | `c79f2ee64603141f8aa1b47d93b7d8a05037a0c0` | [audit-other-repos.md](research/audit-other-repos.md) |
| `adseng/dy-comment-cast` | `31c89a77d1d16c7d0eab45ed6c1a1e04b8c133b2` | [audit-other-repos.md](research/audit-other-repos.md) |
| `chuanyue98/douyin-live-toolkit` | `4b4b7c1e09adf7e8a62b232f2768484836f070f7` | [audit-other-repos.md](research/audit-other-repos.md) |
| `lulajax/DouyinLiveJava` | `b812242787ae9b5f4bbbf4e2239e4eec43318119` | [audit-other-repos.md](research/audit-other-repos.md) |
| `opedium/douyin-live-proto` | `d3b2d9c05513e3a34096c28f1213a171ce882b5e` | [audit-opedium-proto-reference.md](research/audit-opedium-proto-reference.md) |

`zhouzhou-radio-pig` 审计时 HEAD 为 `fe013e8bde036a2dbdb12c4b1bb4e602b8ca2108`，DyHub 子模块固定在 `441276b6cd11262092c1a31868566c8fa4c74a23`。审计期间未修改原项目源码或用户已有的 `使用/hotkeys/keys.ahk` 改动。

## 3. 总体架构

```text
输入房间号/URL
      │
      ▼
RoomResolver ──► RoomResolved { web_rid, room_id, owner_uid, status, raw }
      │
      ▼
SessionConfig ──► SigningProvider ──► Signature { query, headers }
      │                    │
      │                    ├─ Noop（仅显式测试/直连）
      │                    ├─ Static（显式注入）
      │                    └─ HTTP（用户自有签名服务）
      ▼
tokio-tungstenite WebSocket
      │
      ▼
PushFrame ──► 大小检查 ──► gzip 限额解压 ──► Response
      │                                      │
      │                                      ├─ need_ack → ACK PushFrame
      │                                      └─ messages_list
      ▼
decode_message_payload
      │
      ├─ Chat / EmojiChat / FansClub / Control / KnownOpaque / Unknown
      ├─ Member / Banner / RoomStats / RoomUserSeq / RanklistHourEntrance / RoomRank / Like / Social
      ▼
事件标准化、去重、有界队列
      │
      ├─ CLI JSONL
      ├─ Rust SDK 事件消费者
      └─ Webhook 兼容层 ──► 原项目弹幕路由契约
```

整体采用“协议事实层—会话状态机—标准化事件—宿主兼容层”的分层。签名、房间查询、业务路由和传输协议互不耦合，任一平台字段变化应尽可能限制在单一适配边界内。

## 4. Workspace 与模块职责

| Crate/模块 | 职责 | 不负责 |
|---|---|---|
| `douyin-live-proto` | `PushFrame`/`Response`/消息 schema、严格帧解码、gzip 限额、ACK/心跳编码 | 网络连接、凭据、重连、业务路由 |
| `douyin-live-sdk::room` | 房间号/URL 解析、结构化 `web/enter` 响应解析、状态映射 | 签名、WebSocket、自动开播业务 |
| `douyin-live-sdk::credentials` | Cookie/ttwid/UA/Origin/Referer 容器与日志脱敏 | 浏览器扫码登录、平台账号管理 |
| `douyin-live-sdk::signing` | 可替换 `SigningProvider`、Rust 原生 WebSocket 签名、静态/HTTP Provider | 内嵌 JS 引擎、未经授权的签名脚本 |
| `douyin-live-sdk::session` | 连接、签名调用、心跳、ACK、空闲超时、重连、事件转换 | UI、歌单、OBS |
| `douyin-live-sdk::dedupe` | 有容量与 TTL 的事件去重 | 协议级消息排序 |
| `douyin-live-sdk::queue` | Tokio bounded mpsc 与丢弃指标 | 无界缓存 |
| `douyin-live-sdk::metrics` | 帧、消息、ACK、心跳、重连、异常、丢弃计数 | 远程监控后端 |
| `douyin-live-sdk::command` | 原项目弹幕指令解析、软优先级与路由规则 | 实际状态机持久化 |
| `douyin-live-sdk::webhook` | DyHub JSON/HMAC 校验、事件映射、Axum 服务 | 代替宿主业务决策 |
| `douyin-live-testkit` | 脚本化模拟 WebSocket 服务端与故障注入 | 冒充真实平台协议验证 |
| `douyin-live-cli` | `resolve`、`watch`、`webhook-server`、`decode-frame` 与离线诊断 | GUI 或宿主业务逻辑 |

模块源码位于 [`crates/douyin-live-sdk/src`](../crates/douyin-live-sdk/src)。实现是否可编译、测试是否通过以 CI 和测试报告为准，不通过架构文档推断。

## 5. 房间与会话身份

### 5.1 标识分层

必须区分以下标识：

- `web_rid`：用户输入或直播 URL 中的公开房间号，也是原项目配置和 Webhook 路由使用的房间标识。
- `room_id`：`web/enter` 返回的内部 webcast 房间 ID。
- `owner_uid`：主播用户 ID，用于签名或诊断，不得用硬编码常量兜底。
- `user_unique_id`：连接查询参数中的用户标识；其来源和语义需实机验证，缺失时应报错或显式使用配置值。

禁止把一个字符串同时当作 `web_rid` 和内部 `room_id`。对外默认事件房间字段应保留宿主熟悉的 `web_rid`，诊断事件可附带内部 ID。

### 5.2 状态模型

公共 `LiveStatus` 包含：

- `Connecting`
- `Live`
- `Reconnecting`
- `Ended`
- `Stopped`
- `Error`
- `Unknown`

其中前六项主要用于会话生命周期；`Unknown` 用于房间查询字段缺失、冲突或暂时无法判定。房间查询与连接状态不应混为单一枚举，后续可增加独立的 `RoomAvailability` 模型。

当前解析策略：

- `room.status == 2` 映射为 `Live`。
- `room.status == 4` 映射为 `Ended`。
- 其余 `room.status` 映射为 `Unknown`。
- 顶层 `room_status` 存在源码语义冲突，只保留原始值并标为 `Unknown`。
- `WebcastControlMessage.status == 3` 作为下播信号。

该策略是可测试的保守基线，不表示所有平台枚举已完成确认。真实状态迁移需同时积累房间查询与控制消息样本。

## 6. 签名、认证与凭据边界

### 6.1 SigningProvider

`SigningProvider` 接收房间 ID、用户唯一 ID、毫秒时间、cursor 和 `internal_ext`，返回附加 query 参数和请求头。它不接收或返回明文 Cookie 日志。

默认策略：

1. 核心库不捆绑任何第三方签名脚本或混淆 JavaScript。`NativeWebSocketSigningProvider` 是依据公开协议行为独立重写的 Rust 实现，不复制参考仓库源码或 AGPL 资产。
2. `NoopSigningProvider` 只用于显式配置的本地 mock 或已知无需签名的受控环境，并在首次心跳时警告。
3. `StaticSigningProvider` 用于测试或调用方明确提供的短期材料。
4. `NativeWebSocketSigningProvider` 生成当前协议形态的 16 字符 WebSocket `signature`，`HttpSigningProvider` 用于调用用户自有签名服务；两者错误都必须显式返回。
5. 每次连接/重连都重新调用 Provider，避免复用已过期签名。

后续若增加 `Header` 回显、请求上下文版本、过期时间、Provider 能力声明或结果缓存，应保持现有 trait 的向后兼容扩展。

### 6.2 凭据

`Credentials` 保存显式注入的 Cookie，也提供 `ensure_ttwid`。CLI 在需要签名的真实连接且没有现成 `ttwid` 时调用该方法，使用 `reqwest::Client::builder().no_proxy()` 直连 `https://live.douyin.com/`，只接受服务器 `Set-Cookie` 中的 `ttwid`。它不会生成随机值，缺失或请求失败会返回明确错误。`Debug` 输出只显示 Cookie 名称并脱敏值。SDK 不实现扫码登录窗口，也不默认把 Cookie 写入磁盘。

安全要求：

- 错误与日志不得输出完整 Cookie、Bearer Token、签名 URL query 或签名服务响应体。
- 真实 Cookie 只能来自授权账号，不进入仓库、fixture、Issue 或测试快照。
- 房间、账号与 Cookie 的并发绑定策略属于宿主凭据管理器；SDK 只提供隔离的会话输入。
- 登录态与匿名态可获得的事件集合可能不同，必须作为能力说明而非静默承诺。

## 7. 协议与连接状态机

### 7.1 帧处理

1. 在 protobuf 解码前检查原始二进制帧大小，默认上限 2 MiB。
2. 解码 `PushFrame`，区分 `hb`、`ack`、`msg`/`push`/空类型和未知 payload type。
3. 根据 `compress_type` 与 gzip magic 判断压缩；不支持的显式压缩算法直接报错。
4. 使用流式限额解压，默认解压后上限 8 MiB；损坏或超限返回独立错误。
5. 解码 `Response`，保留 `need_ack`、`internal_ext`、`cursor` 和 `heartbeat_duration`。
6. 参考清单内 method 解码失败产生 `ProtocolError`；尚未建立稳定字段映射的参考 method 保留为 `KnownOpaque`；清单外 method 才是 `Unknown`，三者不得混淆。

默认上限和字段编号属于可版本化协议配置。当前不采用“解压失败后退回原始 payload”的容错方式，因为它会把压缩损坏伪装成 protobuf 错误。

### 7.2 ACK

当前基线在 `Response.need_ack == true` 时发送二进制 `PushFrame`：

```text
log_id       = 原 PushFrame.log_id
payload_type = "ack"
payload      = Response.internal_ext UTF-8 bytes
```

Go 参考实现报告了 `PushFrame` header 中 `im-internal_ext` 与 `Response.internal_ext` 可能不同，并在 header 分支未再次检查 `need_ack`。在取得字节级真实样本前，不采用该差异作为默认行为；未来可在明确策略下增加 header 回显和双来源回归。

### 7.3 心跳与空闲检测

- 默认 `HeartbeatMode::Binary`：发送应用层二进制 `PushFrame(payload_type="hb")`。
- 可选 `HeartbeatMode::WebSocketPing`：发送携带同一 protobuf 载荷的 WS PING。
- WebSocket Ping 控制帧必须及时回复 Pong。
- 独立维护最后活动时间和 `idle_timeout`，防止连接看似存活但长期没有有效帧。
- `Response.heartbeat_duration` 当前被解码保留；是否覆盖本地间隔仍需真实样本验证。
- 默认 10 秒间隔只是安全基线，不代表平台建议值；应允许配置并遵守平台规则。

## 8. 重连、终止与幂等

### 8.1 重连

`ReconnectPolicy` 提供：

- 基础延迟（默认 3 秒）
- 最大延迟（默认 60 秒）
- 可选最大尝试次数（0 表示不设固定上限）
- 稳定运行重置窗口（默认 60 秒）
- 有界 jitter（默认 20%）

每次重连必须重新签名并更新时间相关 query。多 endpoint 之间轮换，初始连接失败与连接后异常断开走统一重试预算。显式停止、明确下播和不可恢复错误不得继续重连。

### 8.2 事件去重

`EventDeduplicator` 使用有容量、带 TTL 的键集合。已识别的内容事件以 `(room_id, method, msg_id)` 去重。同 ID 的不同类型各自投递。ID 缺失或为 0 时，Chat、EmojiChat、FansClub 按房间、类型、用户 ID 和正文去重，其他房间动态逐条投递，避免吞掉周期更新。控制消息和未知类型不参与去重。心跳发送成功不会刷新接收空闲计时器。

### 8.3 背压

事件通过有界 Tokio mpsc 队列输出。慢消费者导致队列满时，内核不无限分配内存，而是记录 `queue_dropped`/队列满错误并保持协议状态可诊断。是否“断开连接以触发补拉”“丢弃最旧”或“阻塞生产者”由上层策略选择；当前默认不在协议读循环中无限阻塞。

## 9. 可观测性

会话至少暴露以下指标：

- 接收帧数、字节数、拒绝帧数
- 消息总数、Chat、FansClub、LiveStatus，以及每种[房间动态](./room-events.md)的独立计数
- 未知 method 与已知消息损坏数
- 已发送 ACK、心跳、收到的 WS Ping
- 重连次数、去重丢弃、队列丢弃
- 会话运行时间

指标只用于本地诊断和可复现实验；真实性能对比还必须记录硬件、网络、房间负载、事件类型、构建配置与原始日志。

## 10. Webhook 与宿主兼容层

DyHub 兼容层必须按原始 HTTP body 计算 HMAC-SHA256，使用常量时间比较校验 `X-DyHub-Signature: sha256=<hex>`；仅接受 `type == "chat"`，去掉 `[...]` 表情占位后过滤空文本，并把 `user.fansClub` 映射为 badge。

兼容层随后把归一化弹幕交给 `DanmakuRouter`，保持原项目的房间约束、指令解析、3 秒去重、灯牌自动通过、队列满、每人上限和重复歌策略。SDK 不持久化宿主队列，也不替宿主执行 `approve`、`reject`、`startNext` 或 `autoStart` 状态迁移。

详细字段和验收条目见 [compatibility.md](compatibility.md)。

## 11. 测试与证据架构

| 层级 | 工具 | 可证明内容 | 不可证明内容 |
|---|---|---|---|
| 协议单元测试 | `douyin-live-proto` | 编码、限额、错误分类、字段映射 | 平台当前是否发送这些字段 |
| SDK 单元测试 | 内存去重/队列/状态解析 | 边界行为、退避、映射 | 真实网络时序 |
| 模拟 WS 集成测试 | `douyin-live-testkit` | ACK、心跳、断线、重连、重复、坏帧、状态切换 | 真实签名/服务端兼容 |
| Webhook HTTP 测试 | Axum 本地服务 | 原始 body HMAC、JSON 契约、路由结果 | DyHub 生产版本互操作 |
| 原项目 Node 测试 | 原仓库测试 | 宿主既有行为基线 | Rust 实现正确性 |
| 脱敏真实帧回放 | 授权环境取得 | 指定日期/账号/房间的字段兼容 | 所有房间与未来版本 |
| 真实连接测试 | 授权房间与合法 Provider | 当时链路可用性 | 长期稳定性 |
| 性能对比 | 固定环境与负载 | 指定条件下的 CPU/RSS/延迟/完整性 | 泛化性能承诺 |

授权房间短测已解除“完全无法连接”的阻塞；脱敏真实帧回放、长期协议兼容和 DyHub/Rust 性能对比仍保持“阻塞/未验证”。

## 12. 当前缺口与下一步

1. 编译、格式化和三平台 CI 结果必须由实际执行产生，不得预填“通过”。
2. `heartbeat_duration` 生效策略、ACK 头来源和 `room_status` 语义需要字节级真实样本。
3. 原生签名器与平台协议版本绑定，平台更新后可能失效。真实连接必须配合合法的短期凭据验证，不能把固定向量测试当作线上兼容性保证。
4. 房间查询已在授权房间匿名直连成功一次；高频限流、不同状态与完整 `a_bogus`/Cookie 适配仍需继续确认。
5. 已有一组授权房间短时连接指标；真实脱敏帧和 DyHub/Rust 性能对照仍无数据。
6. 仓库声明 MIT，但根目录许可证文本、依赖许可证审计和第三方声明仍需在发布前补齐。

