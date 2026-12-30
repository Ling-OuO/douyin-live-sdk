# DyHub 源码审计报告（Phase 0）

> 审计对象：`https://github.com/ymstar/dyhub`  
> 固定提交：`441276b6cd11262092c1a31868566c8fa4c74a23`  
> 审计快照：2026-12-29 18:52 +08:00  
> 审计角色：`/root/audit_dyhub`（Phase 0 参考实现审计）  
> 审计性质：源码静态审计；**未执行真实直播连接、未运行 DyHub 测试套件、未做性能基准测试**

---

## 1. 结论摘要

1. **版本一致**：审计时 GitHub `main` HEAD 就是 `441276b6cd11262092c1a31868566c8fa4c74a23`，因此“DyHub 当前版”和 `zhouzhou-radio-pig` 固定的 `441276b` 版本没有源码差异。
2. **DyHub 是双内核中台**：默认 `browser` 内核依赖真实 Chrome/Chromium、Playwright 和 CDP；可选 `lightweight` 内核依赖 Node.js、`ws`、`protobufjs`、`pako` 以及通过 `vm` 加载的第三方签名脚本。两者都不满足新 Rust SDK“运行时不得强制依赖 Node.js、Python、Chromium 或外部 JS 解释器”的目标。
3. **可复用的主要价值在事件契约与可靠性策略**：DyHub 的 `DanmakuEvent` 结构、`roomStatus` 事件、粉丝团字段映射、Webhook JSON/HMAC 契约、崩溃/假死检测、指数退避和房间状态校验，可作为 Rust 实现的行为参考。
4. **许可证边界必须严格处理**：
   - DyHub 主仓为 MIT。
   - `third_party/douyin-sign/a_bogus.js`、`sign.js` 声明来自 AGPL-3.0 的 `saermart/DouyinLiveWebFetcher`。
   - `src/collector/lightweightSession.ts:60-104` 的 `acSignature()` 明确写明移植自 `DouyinLiveWebFetcher/ac_signature.py`，存在 AGPL 衍生/移植边界风险。
   - `src/ui/emoji.js` 参考 `skmcj/dycast`，但上游仓库无明确许可证，DyHub 也未在 `third_party` 中单独声明。
   - **新 Rust SDK 不应复制、捆绑或移植上述签名脚本、`acSignature()` 实现或表情映射表。**
5. **协议实现存在多项可靠性缺口**：
   - 房间状态正则依赖字段顺序，解析失败返回 `null` 并放行连接。
   - gzip 错误、Response 解码错误、ACK 解码错误被静默吞掉。
   - 已知消息解码失败与未知 method 都变成 `unknown`，无法区分协议损坏与新增消息。
   - 心跳固定 5 秒，未使用 `Response.heartbeatDuration`；ACK 无重试/确认队列。
   - 无有界队列和明确背压；Webhook 无重试、死信和失败告警。
   - 初次连接超时/失败的路径不会进入“曾进入 live 后意外断开”的自动重连分支，需在 Rust 实现中重新设计并测试。
6. **测试覆盖薄弱**：仓库共有 3 个测试文件、8 个测试声明，主要覆盖浏览器页面崩溃、自动重连、终态处理和 Chrome profile 持久化；没有 protobuf/gzip、ACK、心跳、normalizer、Webhook、真实帧样本或 lightweight 会话测试。
7. **证据限制**：本次没有取得授权直播间，没有真实连接抖音，没有验证 2026-12-29 当天签名或 WebSocket 是否可用，也没有真实协议帧样本、CPU/RSS/延迟/事件完整性数据。本报告不得被解释为“真实协议兼容性已通过”。

---

## 2. 审计范围、方法与证据限制

### 2.1 范围

- 审计 DyHub `main` 固定提交 `441276b`。
- 审计 DyHub 当前版本相对 `zhouzhou-radio-pig` 固定版本是否存在差异。
- 重点检查：
  - 房间解析与直播状态查询；
  - 账号、Cookie 与凭据管理；
  - 签名 Provider / 签名脚本来源；
  - WebSocket 连接、心跳、ACK；
  - Protobuf 与 gzip；
  - 断线、假死、重连和上下播终态；
  - 标准化事件、用户、粉丝团；
  - 去重、队列、背压；
  - Webhook 兼容契约；
  - 测试覆盖与许可证来源。
- 不修改 `zhouzhou-radio-pig`，不开发 GUI，不复制签名脚本。

### 2.2 方法

- 直接 `git clone` GitHub 超时后，改用 GitHub REST API 获取仓库元数据、提交、issue/PR、release 和 main HEAD。
- 下载并固定 GitHub 提交 ZIP：
  - ZIP：`<workspace>\references\archives\dyhub-441276b.zip`（8,284,395 bytes）
  - 解压目录：`<workspace>\references\dyhub-441276b\dyhub-441276b6cd11262092c1a31868566c8fa4c74a23`
- 使用本地源码逐行检查，并用 commit-pinned GitHub URL 记录证据。
- 对第三方文件计算 SHA-256，并核对上游仓库许可证与原始文件。
- 未发现适用的 `AGENTS.md`。

### 2.3 证据限制与禁止外推

- 没有运行 `npm test`、`npm run typecheck` 或构建流程。
- 没有启动 Chrome，没有执行 `lightweight` 连接。
- 没有向抖音发送任何请求，也没有连接任何直播间。
- 没有验证 `a_bogus.js`、`sign.js`、`acSignature()` 在审计日期的有效性。
- 没有收集或生成“真实协议帧样本”。
- 没有 CPU、RSS、延迟、丢事件率或事件完整性基准数据。
- README 中“约 200MB 内存/房间”“约 20MB/房间”“秒级连接”等属于项目自述，不是本次测量结果，不能进入性能结论。

---

## 3. 固定版本、仓库状态与维护情况

### 3.1 固定标识

| 项目 | 值 |
|---|---|
| 仓库 | `https://github.com/ymstar/dyhub` |
| 固定提交 SHA | `441276b6cd11262092c1a31868566c8fa4c74a23` |
| root tree SHA | `402ac4b1786ceabb3827d5db5e11b7e8eb21b8fb` |
| `src` tree SHA | `3f86e8404658ec8db0649e926d1a9f4a2ee95ae4` |
| `third_party` tree SHA | `f3a4f2e6ecadc049a4ee6b5dac17bef2589b0be3` |
| 提交时间 | `2026-12-24T03:45:19Z` |
| 提交作者 | Ziu |
| 提交标题 | `fix(collector): 采集页崩溃或假死时自动重连 (#19)` |
| 签名验证 | GitHub 报告 `verified: true` |
| 仓库创建时间 | `2026-09-07T01:41:46Z` |
| 最后 push 时间 | `2026-12-24T03:45:19Z` |
| 包版本 | `0.3.1` |
| Node 要求 | `>=20` |
| 主许可证 | MIT，`Copyright (c) 2026 DyHub Contributors` |

### 3.2 维护状态快照

- 83 stars、29 forks、1 个开放 issue；开放 issue 为 #15（征集使用案例），不是已知协议故障。
- 最新 release 为 `v0.3.1`（2026-11-06），之后仍有 `#18`、`#19` 等修复提交。
- 最近提交集中在：
  - `#19` 崩溃/假死重连（2026-12-24）；
  - `#18` Chrome profile 复用，避免 Windows 空口令登录探测（2026-12-14）；
  - `#13` 网页登录 UI 修复（2026-11-06）；
  - `#11` 合并 fork 变更（2026-11-03）。
- 维护活跃度可见，但测试面主要集中在采集器生命周期，协议层回归测试明显不足。

---

## 4. 当前 main 与固定提交 `441276b` 差异矩阵

### 4.1 版本差异

| 维度 | `zhouzhou-radio-pig` 固定版 | 审计时 DyHub `main` | 差异 |
|---|---|---|---|
| Commit SHA | `441276b6cd11262092c1a31868566c8fa4c74a23` | `441276b6cd11262092c1a31868566c8fa4c74a23` | 无 |
| root tree | `402ac4b1786ceabb3827d5db5e11b7e8eb21b8fb` | 同左 | 无 |
| `src` tree | `3f86e8404658ec8db0649e926d1a9f4a2ee95ae4` | 同左 | 无 |
| `third_party` tree | `f3a4f2e6ecadc049a4ee6b5dac17bef2589b0be3` | 同左 | 无 |
| package 版本 | `0.3.1` | `0.3.1` | 无 |
| 结论 | 固定提交即审计时当前 main | 同左 | **无源码差异** |

### 4.2 结论解释

- “当前版”和“441276b 固定版”的对比结果不是一份代码 diff，而是同一份源码。
- 审计重点因此转向该提交本身相对 Rust SDK 目标的协议正确性、可靠性、许可证边界和测试充分性。
- 任何后续 DyHub 提交都应重新固定 SHA 后比较，不能把本报告的结论外推到未来版本。

---

## 5. 整体架构与运行依赖

### 5.1 数据流

`src/index.ts` 的装配关系：

```text
Collector
  -> RawProtoMessage
  -> normalize()
  -> EventDeduplicator(200_000)
  -> EventBus
  -> WebSocket / SSE / Webhook
```

- 默认内核：`browser`。
- 可选内核：`lightweight`，通过 `DYHUB_COLLECTOR=lightweight` 开启。
- 房间状态变更 `roomStatus` 直接发布到 EventBus，不经过事件去重器（`src/index.ts:38-49`）。
- 普通事件在 `src/index.ts:59`（lightweight）和 `src/index.ts:84`（browser）调用 `dedupe.isDuplicate(ev.id)`。

### 5.2 两种内核

| 维度 | browser 内核（默认） | lightweight 内核 |
|---|---|---|
| 采集方式 | Chrome + Playwright + CDP 旁观 WebSocket 帧 | Node `ws` 直连，自己签名、心跳、ACK |
| 签名 | 页面自身完成 | `vm` 加载第三方 JS 签名脚本 |
| 运行依赖 | Node、系统 Chrome/Chromium | Node、`ws`、`protobufjs`、`pako`、第三方 JS |
| 断线识别 | CDP WebSocket/页面 close/crash | WebSocket close/error |
| 礼物前提 | 源码/README 称需登录态 | 源码/README 称需登录态 |
| 跨平台原生替代性 | 不满足（依赖浏览器） | 不满足（依赖 Node 和外部 JS） |

### 5.3 运行时依赖证据

`package.json:44-63`：

- 运行时依赖：`fastify`、`@fastify/static`、`long`、`pako`、`playwright-core`、`protobufjs`、`ws`。
- 开发依赖：`typescript`、`tsx` 等。
- `engines.node >= 20`。
- `browser.ts` 默认探测系统 Chrome/Chromium 并创建持久化 Chrome profile。
- `lightweightSession.ts` 使用 Node `vm.runInContext` 执行外部签名脚本。

---

## 6. 协议链路逐项审计

### 6.1 房间解析与直播状态查询

#### 源码行为

`src/collector/roomMeta.ts`：

- `parseRoomMeta`（25-40）：HTML 实体反转义后，用正则提取 `nickname`、`avatar`、`title`、`uid`、`secUid`；仅用于展示，失败不影响采集。
- `parseRoomStatus`（42-78）：
  - 源码注释称已知 `2 = 直播中`、`4 = 已结束`；
  - 其他值（1、3、5 等）含义未验证；
  - 当前调用方采用“非 2 即不可采集”的白名单策略；
  - 严格正则依赖 `"roomStore" -> "roomInfo" -> "room" -> "id_str" -> "status"` 的字段顺序；
  - 兜底正则更宽，但源码注释承认可能匹配页面中的其他 `room` 对象；
  - 解析失败返回 `null`，调用方会跳过状态校验继续连接。

`src/collector/lightweightSession.ts`：

- `resolveRoomId`（304-335）访问 `https://live.douyin.com/${web_rid}`；
- 最多尝试 3 次，单次超时 12 秒，重试延迟为 `2500ms * attempt`；
- 从 HTML 提取内部数字 `roomId`；
- 如果 `parseRoomStatus` 返回非 `null` 且不为 `2`，设置 `roomClosed=true`、`ended=true`，抛出“直播间已结束或未开播”；
- 如果状态为 `null`，不阻止连接。

`src/collector/liveSession.ts`：

- `waitForLive`（119-136）先 `page.content()` 后解析状态；
- 状态非 `null` 且非 `2` 时设置 `ended=true` 并 `stop()`；
- `getRoomStatus` 捕获异常并返回 `null`。

#### 发现与风险

- 状态解析对页面序列化结构高度敏感，字段顺序变化或页面包含多个 room 对象会造成误判。
- “解析失败继续连接”是 fail-open 设计，源码注释已经承认可能把已下播房间重新判成直播。
- 内部 `roomId` 与用户输入 `web_rid` 是两个不同标识；DyHub 在事件标准化时统一使用输入的 `web_rid`，Rust SDK 必须显式保留这一映射，避免订阅过滤和房间管理错位。
- 直播间状态不应只用单个整数字段或页面正则表达；Rust SDK 应把 live/ended/unknown/error 建模为明确状态，并对 `unknown` 采取可配置策略。

---

### 6.2 认证、Cookie 与凭据管理

#### 源码行为

`src/collector/accountStore.ts`：

- 登录态识别键：`sessionid`、`sessionid_ss`、`sid_tt`、`sid_guard`。
- `parseCookieStr` 支持 `"k=v; k=v"` 与 `Set-Cookie` 行，解析 `expires` / `max-age` 的最早过期时间。
- 账号持久化到 `data/accounts/<id>.json`，包含原始 cookie 字符串。
- `DYHUB_COOKIE` 覆盖默认账号 cookie。
- `Collector.connect` 需要可用账号；无默认账号时抛错。
- 同一房间被一个账号占用时，其他账号连接返回 409；旧会话已关闭后允许重新绑定。

`src/collector/loginWindow.ts`：

- 通过真实 Chrome 打开 `https://www.douyin.com/`，用户扫码/验证码登录；
- 每 1500ms 轮询 cookie，发现 `sessionid_ss` 或 `sessionid` 即保存；
- 最长等待 10 分钟，需要图形界面；无显示环境会失败。

`src/collector/lightweightSession.ts`：

- 模块级 `sharedJar` TTL 15 分钟，失败短缓存 60 秒。
- 每个会话可传入独立 cookie，形成 `ownJar`，优先于共享 jar。
- `ensureSharedCookies`（134-184）依次访问 `www.douyin.com` 和 `live.douyin.com`，最多 3 次，每次 10 秒超时，并尝试获取 `ttwid`、`__ac_nonce` 后计算 `__ac_signature`。
- 打开 WebSocket 时在握手头中发送固定 UA 和完整 Cookie。

`src/collector/browser.ts`：

- 有账号 cookie 时为房间创建独立 `BrowserContext`，并把 cookie 注入 `.douyin.com`；
- 无 cookie 时使用共享匿名 context；
- Chrome profile 固定在 `data/browser-profile`，用于复用初始化后的目录，避免 Windows 非域环境每次新 profile 触发空口令登录探测（issue #17/#18）。

#### 发现与风险

- Cookie 以明文 JSON 保存，权限、加密、文件系统隔离和日志脱敏需要由新 SDK 重新设计。
- 多账号必须隔离；DyHub 的历史 #5 表明共享 cookie 会导致多房间互踢、礼物丢失。
- 礼物事件依赖登录态（README 与 issue #1 均提及）；Rust SDK 必须把匿名/登录态能力差异作为明确能力，而不能承诺匿名连接能收到全部事件。
- 账号轮换、过期、失效和 cookie jar 刷新应独立于协议核心，便于注入测试和替换签名/认证实现。

---

### 6.3 签名 Provider 与第三方脚本

#### 源码行为

`src/collector/lightweightSession.ts`：

- `loadSignApi`（42-58）读取 `third_party/douyin-sign/a_bogus.js`、`sign.js`，通过 Node `vm.runInContext` 执行，进程级缓存。
- `acSignature`（60-104）注释明确写明“移植自 `DouyinLiveWebFetcher/ac_signature.py`”。
- `buildWssUrl`（337-375）硬编码：
  - `wss://webcast100-ws-web-lq.douyin.com/webcast/im/push/v2/`
  - `app_name=douyin_web`
  - `version_code=180800`
  - `webcast_sdk_version=1.0.14-beta.0`
  - `compress=gzip`
  - `device_platform=web`
  - 固定 Chrome/Edge 140、Windows、Asia/Shanghai 等浏览器参数
  - `heartbeatDuration=0`
- `startInternal`（377-412）构造签名参数：
  ```text
  live_id=1,aid=6383,version_code=180800,webcast_sdk_version=1.0.14-beta.0,
  room_id=<内部roomId>,sub_room_id=,sub_channel_id=,did_rule=3,
  user_unique_id=<内部roomId>,device_platform=web,device_type=,ac=,identity=audience
  ```
  对签名串计算 MD5，再调用 `get_sign(md5)`。
- WebSocket 握手超时 15 秒，发送 UA 和完整 Cookie。

`third_party/douyin-sign/README.md`：

- `a_bogus.js` 用于 HTTP 接口 `a_bogus`；
- `sign.js` 用于 WebSocket 连接签名（X-Bogus，webmssdk 反混淆产物）；
- 两者来自 `saermart/DouyinLiveWebFetcher`，声明为 AGPL-3.0；
- DyHub 声称作为独立第三方组件通过 `vm` 加载、不修改、不并入 MIT 代码；
- 该目录也明确提示签名算法可能随平台更新失效，需要更新脚本或回退 browser 内核。

#### 发现与风险

- `a_bogus.js`（19,065 bytes，SHA-256 `0C3D5EC7C2555D43D3138611761615E6D0559A8D65A20D0383072AAC2BEB1BF0`）和 `sign.js`（485,197 bytes，SHA-256 `81FB78A5E8728AF99FFB9D20625B01BCEDC43A82B05E3BEF79E2BC0D29CCFF5D`）属于高风险 AGPL 资产。
- `acSignature()` 写在 MIT 主仓源码中，且明确来自 AGPL 上游的 `ac_signature.py`；这不能仅凭 `third_party` 目录声明就视为“不并入”。新 SDK 必须独立实现或取得明确授权，不能复制。
- 硬编码 endpoint、版本号、浏览器指纹和固定签名参数会增加协议漂移风险；Rust SDK 应把它们封装为可配置、可观测的会话参数，并支持签名 Provider 替换。
- 本次没有验证任何签名算法的正确性或有效期。

---

### 6.4 原生 WebSocket 连接

#### 源码行为

`src/collector/lightweightSession.ts`：

- 使用 `ws` 包创建连接，`headers` 携带 UA 与 Cookie，`handshakeTimeout=15_000`。
- 连接成功后启动 5 秒固定心跳定时器。
- `unexpected-response` 将 HTTP 状态码包装成握手失败错误。
- `close` 在非主动停止时调用 `fail()`。
- `message` 直接转成 `Uint8Array` 后交给 `onFrame()`。
- `onFrame()` 外层 `try/catch` 捕获所有异常并静默忽略。

`src/collector/liveSession.ts`：

- 浏览器内核监听 CDP `Network.webSocketFrameReceived`；
- 用 `requestId` 记录真正收到 `msg`/`push` 的 WebSocket；
- 只有这些推送连接全部关闭，才把会话标记为 `closed`，避免页面其他 WebSocket 干扰。

#### 发现与风险

- DyHub 没有多 endpoint 备选、连接级指标（握手耗时、重连次数、ACK 延迟）或显式背压。
- `onFrame` 静默吞异常会让协议错误难以定位，Rust SDK 应至少记录分类计数和可观测错误。
- 浏览器内核的“只跟踪实际推送过消息的 WebSocket”是值得保留的思路，但原生 SDK 不需要 CDP 层，应直接管理单连接状态机。

---

### 6.5 Protobuf、gzip 与帧解码

#### 源码行为

`src/proto/douyin.proto.ts`：

- `PushFrame`：17-26；
- `Response`：29-40，包含 `heartbeatDuration=8`、`needAck=9`、`internalExt=5`；
- `Message`：42-47；
- 具体消息：Chat、EmojiChat、Gift、Member、Like、Social、RoomUserSeq；
- 用户、图片、财富等级、粉丝团等字段定义在 134-187；
- `MESSAGE_TYPES`（223-231）声明 7 个已知 method。

`decodeFrame`（233-274）：

- 先解码 `PushFrame`；
- 仅当 `headers['compress_type'] === 'gzip'` 时使用 `pako.ungzip`；
- gzip 失败直接返回空消息，不向上抛出；
- 仅当 `payloadType` 为 `msg` 或 `push` 时解码 `Response`；
- `Response` 解码失败被静默忽略；
- 只保留 method 非空的 `Message`。

`decodeMessageBody`（276-287）：

- method 不在 `MESSAGE_TYPES` 中返回 `null`；
- 已知 method 解码抛错也返回 `null`。

`decodeAckInfo`（289-319）：

- 独立再解析一次 `PushFrame`；
- gzip 错误或 `Response` 解码错误都返回 `{ needAck: false, internalExt: '' }`。

`longToStr`（321-328）：

- 将 Long/bigint/对象转换为十进制字符串，避免 JavaScript 64 位精度损失。

#### 发现与风险

- gzip 错误、Response 错误、已知消息 payload 损坏都被吞掉，消费者无法区分“网络异常帧”“协议版本变化”“未知业务消息”。
- `normalizer.ts` 顶部注释称“解析失败返回 null”，但实际对 `!decoded` 返回 `unknown` 事件；已知消息损坏和未知 method 的结果相同。
- `UnknownEvent` 类型中虽声明 `payloadBase64?`，实际 normalizer 只输出 `{ method }`，没有保留原始 payload，不利于离线回放和协议回归。
- 字段定义注释称参考了 dycast、DouyinLiveWebFetcher、DouyinBarrageGrab 等观察来源；Rust SDK 应独立建模并记录协议字段来源与版本。
- 缺少字段版本协商和兼容性测试；应在 Rust 侧建立严格错误分类、未知字段保留策略和金丝雀解码测试。

---

### 6.6 心跳与 ACK

#### 源码行为

`src/collector/lightweightSession.ts`：

- `PushFrame` 编码器定义在 24-28；
- 连接 `open` 后每 5 秒发送一次 `PushFrame(payloadType="hb")`；
- 收到任意非 `hb` 帧时，在 414-426 调用 `decodeAckInfo`；
- 若 `needAck` 为真，发送：
  ```text
  PushFrame(logId, payloadType="ack", payload=Response.internalExt 的 UTF-8 bytes)
  ```
- 没有 ACK 重试、ACK 超时、确认队列或发送失败重试。
- 没有读取或应用 `Response.heartbeatDuration`，尽管 proto 已定义该字段。
- 查询参数中固定发送 `heartbeatDuration=0`。

#### 发现与风险

- 固定 5 秒心跳无法跟随服务端下发的动态心跳间隔。
- ACK 只发送一次，且发送异常会落入外层 `try/catch` 被吞掉。
- 若 gzip 或 Response 解码失败，ACK 被错误地跳过（`needAck=false`），可能导致服务端停止推送而本地没有明确错误。
- Rust SDK 应实现：
  - 可配置/可动态更新的心跳；
  - ACK 状态机、发送确认和失败分类；
  - 对 malformed gzip、Response、ACK 字段的结构化错误；
  - 心跳、ACK 延迟和缺失的可观测指标。

---

### 6.7 断线重连、假死检测与上下播状态

#### 源码行为

`src/collector/collector.ts`：

- 默认参数（123-126）：
  - `autoReconnect = true`
  - `reconnectDelayMs = 3000`
  - `staleFrameTimeoutMs = 90000`
  - 状态轮询间隔 `pollIntervalMs = 2000`
- 只有曾进入 `live` 的会话，在意外变为 `closed`/`error`、尚未标记 `ended` 时触发自动重连（389-436）。
- 稳定直播 60 秒后清空退避计数（426-427）。
- 退避公式（452-463）：`min(reconnectDelayMs * 2^attempts, 60000)`。
- 手动 `disconnect()` 取消排队重连（293-313）。
- `ended` 为真时不重连（430-433）。
- `handleDeadSession`（441-450）标记旧会话、停止它并安排重连。
- `reconnectRoom`（465-479）调用 `connect`，失败后再次安排重连。

`src/collector/liveSession.ts`：

- `pushSockets` 记录实际收到推送帧的 CDP WebSocket。
- 页面 `close`、`crash` 都转为 `closed` 并上报错误（102-116）。
- `crash` 监听由 #19 增加，修复渲染进程崩溃不触发 `page.close` 导致状态永久停在 live 的问题。
- 主动 `stop()` 设置 `stopped=true`，之后迟到事件不会上报为崩溃（241-257）。

`src/collector/lightweightSession.ts`：

- WebSocket `close` 在非主动停止时调用 `fail()`，通常转为 `error`；
- 收到消息后状态转 `live`；
- `stop()` 关闭定时器、终止 WebSocket 并置为 `closed`。

#### 发现与风险

- 初始连接失败/超时是一个显著状态机缺口：`waitForLive(30_000)` 超时只返回 `false`，不一定把会话改为 `closed`/`error`；`doConnect` 只设置进度错误，而自动重连逻辑只对 `liveSessions` 或 `reconnectRoom` 的 `connect` 异常路径生效。初次连接卡在 `connecting` 或初次失败后是否重试需要 Rust SDK 明确建模和测试。
- 轮询周期 2 秒、假死阈值 90 秒是写死默认值，Rust SDK 应可配置并记录触发原因。
- “只有曾进入 live 才自动重连”与“初次连接失败是否重试”是两种不同策略；Rust 侧应分别定义 `connect_retry` 和 `session_reconnect`，避免混淆。
- `ended` 终态与手动停止都应阻止重连；该行为有现有测试覆盖，但仅基于 `FakeSession` 或 mock page，没有真实网络验证。

---

### 6.8 事件标准化、用户与粉丝团

#### 源码行为

`src/types/events.ts`：

- 事件类型（18-26）：`chat`、`gift`、`member`、`like`、`follow`、`room`、`roomStatus`、`unknown`。
- `DanmakuUser`（29-37）：`id`、`nickname`、`avatar`、`secUid`、`payLevel`、`fansClub`、`badges`。
- `DanmakuFansClub`（39-45）：`name`、`level`、`status`、`anchorId`。
- Chat parts（59-73）：`text`、`emote`、`mention`，另含 `sticker`、`emojiId`。
- Gift（75-91）：`giftId`、`giftName`、`giftIcon`、`diamondCount`、`repeatCount`、`comboCount`、`groupCount`、`repeatEnd`、`groupId`、`combo`、`sendType`、`traceId`。
- `roomStatus`（113-122）：`status` 为 `connecting | live | closed | error | stopped`，可带 `message`。

`src/pipeline/normalizer.ts`：

- `toUser`（18-32）：优先 `idStr`，否则 `longToStr(id)`；映射昵称、头像、secUid、财富等级、粉丝团、勋章。
- 会员徽章：`SUBSCRIBE_BADGE = 59`；通过 `subscribe_` URL 与 `yearly` 区分 `V` / `V年`（34-54）。
- `toFansClub`（56-68）：映射 `User.fansClub.data`：
  - `clubName = 1`
  - `level = 2`
  - `userFansClubStatus = 3`
  - `anchorId = 6`
  - 名称为空且等级为 0 时忽略。
  - `status` 使用 truthy 判断，值为 `0` 时会变成 `undefined`，这是一个兼容性细节风险。
- 富文本（76-107）：图片段转 `emote`，用户段转 `mention`，文字段转 `text`；Chat 优先 `rtfContentV2`，回退 `rtfContent`（168-177）。
- EmojiChat（179-193）：转为 `chat` 事件，`sticker=true`，`content` 取 `defaultContent` 或表情名。
- Gift（195-219）：映射礼物 ID、名称、图标、钻石数、组数量、连击、结束标记、groupId、traceId 等。
- `createTime`（127-134）：小于 `1e12` 视为秒，乘 1000；无效/0 回退当前时间。
- `roomId` 使用会话输入的可识别 `web_rid`，而非消息体内部房间号。
- 未知 method 或解码失败最终都走 `unknown` 事件；没有区分二者。
- 正常已知消息 ID 为 `msg.msgId || decoded.msgId`；若平台未给 `msgId`，事件 ID 可能为空字符串，进而影响去重器。

#### 兼容性要点

- Rust SDK 的 Webhook 兼容事件应保留 DyHub 的字段名、大小写、字符串化 64 位 ID、`platform: "douyin"`、`type` 枚举、`ts`/`receivedAt` 毫秒时间戳。
- 粉丝团字段必须保持 `name`、`level`、`status`、`anchorId` 语义；建议对 `status=0` 保留数值 `0`，不要沿用 truthy 丢失。
- 对已知消息损坏、未知 method、未知字段和空 `msgId` 应分别有明确策略；不能把已知消息损坏静默伪装成 `unknown`。

---

### 6.9 消息去重、队列与背压

#### 源码行为

`src/pipeline/dedupe.ts`：

- `EventDeduplicator` 使用 `Set` + FIFO 数组；
- 默认容量 100,000，`src/index.ts:28` 实际使用 200,000；
- `isDuplicate(id)` 只按 ID 判断；
- 未包含 `roomId`、`type`、`method` 或 payload 哈希；
- `roomStatus` 事件在 `src/index.ts:38-49` 明确绕过去重。

`src/pipeline/eventBus.ts`：

- `publish` 同步遍历订阅者，捕获单个订阅者异常；
- 没有队列长度、丢弃计数、订阅者背压或事件重放。

`src/dispatch/wsServer.ts` / `sseServer.ts`：

- WS 只检查 `readyState === OPEN`，未检查 `bufferedAmount`；
- SSE 直接写响应流，没有背压策略；
- 两者均无每客户端队列上限。

`src/dispatch/webhook.ts`：

- 每个事件触发异步 `fetch`，没有并发上限、重试、死信队列或队列长度指标。

#### 发现与风险

- 去重依赖平台 `msgId`；空 ID 会把不同消息当成同一 ID，而重复 ID 又可能属于不同房间或类型。
- 没有有限队列和背压，慢消费者或慢 Webhook 可能造成内存持续增长。
- 重连补拉、重复推送、异常重放都缺少可观察的丢弃/重复统计。
- Rust SDK 应采用有界队列、明确溢出策略、按事件源/房间/ID 作用域去重，并记录背压指标。

---

### 6.10 Webhook 兼容层

#### 源码行为

`src/dispatch/webhook.ts`：

- `WebhookTarget`（12-18）：`id`、`roomId`、`url`、可选 `secret`、可选 `types`。
- 过滤（43-49）：
  - `roomId === "*"` 匹配全部房间，否则精确匹配；
  - `types` 非空时仅投递指定事件类型。
- 请求（51-63）：
  - `JSON.stringify(ev)` 生成请求体；
  - `Content-Type: application/json`；
  - 有 `secret` 时计算 `HMAC-SHA256(secret, body)`；
  - Header：
    ```text
    X-DyHub-Signature: sha256=<hex digest>
    ```
  - `AbortSignal.timeout(5000)`，5 秒超时。
- 结果处理（64-69）：
  - 只有 `r.ok` 才递增 `delivered`；
  - 非 2xx、网络错误静默忽略；
  - 无重试、死信、重放保护、时间戳头。

`src/api/server.ts`：

- 新增 Webhook 时，若 `roomId !== "*"` 且房间未活跃，会自动调用 `collector.connect(roomId)`。
- Webhook 事件是完整标准化 `DanmakuEvent` JSON。

#### Rust 兼容层要求

- 必须对实际发送的 JSON 字节计算 HMAC-SHA256，不能重新序列化后计算而改变字节。
- 保留 `X-DyHub-Signature: sha256=<hex>` 格式。
- 保留 `roomId` 精确匹配/`*`、`types` 过滤语义。
- 保留完整事件 JSON 字段，尤其是 `id`、`roomId`、`platform`、`type`、`ts`、`receivedAt`、`user`、`data`。
- 可以在内部增加重试、死信、并发上限和可观测指标，但应明确区分“DyHub 兼容契约”与“Rust SDK 可靠性增强”。
- 必须用原项目的 Webhook 消费测试或独立 fixture 验证，不依赖“看起来相同”。

---

### 6.11 浏览器内核额外能力与边界

`src/collector/liveSession.ts` 和 `src/collector/browser.ts` 还实现了：

- 以登录账号在页面输入框发送弹幕；
- 从页面/播放器请求中提取 FLV/HLS 直播流地址；
- 截取直播画面 JPEG；
- 通过 CDP 监听 WebSocket 帧；
- 复用固定 Chrome profile。

这些能力不是 Phase 1 原生弹幕采集内核的必要范围，且依赖浏览器和页面 DOM，不应迁移进 Rust SDK 核心。浏览器内核更适合作为：

- 协议字段和事件字段的参考实现；
- 需要人工登录或采集页面行为时的临时回退；
- 与原项目兼容性对比的参考环境（仍需授权直播间和人工确认）。

---

## 7. DyHub 能力与 Rust SDK 目标差异矩阵

| 能力 | DyHub 实现 | 对 Rust SDK 的结论 |
|---|---|---|
| 房间解析 | HTML 正则提取 `web_rid -> 内部 roomId` | 必须独立实现；避免依赖易碎正则，保留明确错误分类 |
| 直播状态 | 已知 2/4，非 2 拒绝，未知/null 放行 | 需要明确 `Live/Ended/Unknown/Error` 状态，不默认放行未知 |
| 账号与 Cookie | 明文 JSON，多账号隔离，登录窗口 | 需要安全凭据抽象、隔离、过期/刷新与可测试注入 |
| 签名 | `vm` 加载 AGPL JS + AGPL `acSignature` 移植 | 必须改为可替换 `SigningProvider`；不得捆绑/移植未经授权代码 |
| WebSocket | Node `ws` 固定 endpoint | 原生 Rust WebSocket，可配置 endpoint、超时、取消、状态机 |
| Protobuf/gzip | `protobufjs` + `pako`，错误多处静默 | 原生 Rust 解码，结构化错误分类、未知字段保留、回归样本 |
| 心跳 | 固定 5 秒 | 支持服务端 `heartbeatDuration` 与可配置覆盖 |
| ACK | 单次发送，无重试/确认 | 需要 ACK 状态机、超时、重试与指标 |
| 重连 | 曾 live 后 closed/error 才重连；初连缺口 | 分离初始连接重试与会话断线重连，完整状态机测试 |
| 去重 | 全局 20 万 FIFO，按 `msgId` | 作用域化去重、空 ID 策略、可观测重复率 |
| 队列/背压 | 无界或缺失 | 有界队列、溢出策略、背压指标 |
| 事件 | 8 类 `DanmakuEvent`，含粉丝团 | 兼容 Webhook JSON 字段，并补充明确 raw/error 事件 |
| Webhook | 5 秒超时，无重试/死信 | 兼容签名/JSON，同时补齐重试、死信和监控 |
| 运行时 | Node >=20，browser 内核需 Chrome，lightweight 需 JS 引擎 | 运行时不得强制依赖 Node/Python/Chromium/外部 JS |

---

## 8. 历史问题与故障轨迹

| Issue/PR | 主题 | 对 Rust SDK 的启示 |
|---|---|---|
| #1 | 礼物数据只有登录态才能获取 | 匿名与登录态能力必须显式区分，不能承诺全量事件 |
| #2 | 弹幕字段解析错误，礼物字段对应错误 | Protobuf 字段必须用真实/脱敏 fixture 回归 |
| #3/#4 | 礼物/进场字段恒为 0，同一礼物重复推送，createTime 单位混用 | 统一字段映射、去重策略和毫秒时间戳 |
| #5 | 多房间共享 Cookie 互踢、丢礼物 | 账号隔离和房间-账号绑定是一等需求 |
| #6 | 再次出现礼物获取问题 | 登录态/签名/协议漂移需要可观测降级 |
| #7/#8 | 已结束/未开播房间仍显示直播中 | 状态校验失败不能无条件放行 |
| #9 | `LightweightSession.stop()` 状态和 status 字段注释修正 | 终态、停止、错误状态必须由状态机保证 |
| #10 | 新增 `roomStatus` 事件 | 上下播/错误需要标准化事件通知，而非仅轮询接口 |
| #12/#13 | 网页登录 UI/容器环境登录窗口问题 | 凭据登录路径应与采集内核解耦 |
| #17/#18 | Windows 新 Chrome profile 触发空口令登录探测/账户锁定 | 浏览器回退路径必须谨慎管理 profile；原生 SDK 不复制浏览器方案 |
| #19 | 页面崩溃或 90 秒无帧假死自动重连 | 崩溃、假死、手动停止、直播结束应分别建模并测试 |

---

## 9. 许可证与来源矩阵

### 9.1 文件与许可证

| 资产/位置 | 证据 | 许可证结论 | 新 SDK 处理 |
|---|---|---|---|
| DyHub 主仓 | `LICENSE`：MIT，`Copyright (c) 2026 DyHub Contributors`；SHA-256 `A7DF3CDEB1C7A79A2E251BC9D1A462AF93D64DD50D09BF7EA3B19BFC89924C00` | MIT | 可作为架构/协议行为参考，保留 MIT 归属 |
| `third_party/douyin-sign/a_bogus.js` | 19,065 bytes；SHA-256 `0C3D5EC7C2555D43D3138611761615E6D0559A8D65A20D0383072AAC2BEB1BF0`；`third_party/douyin-sign/README.md` 声明来自 `saermart/DouyinLiveWebFetcher` | 上游 AGPL-3.0 | 不复制、不捆绑、不移植；仅通过授权 Provider 接入 |
| `third_party/douyin-sign/sign.js` | 485,197 bytes；SHA-256 `81FB78A5E8728AF99FFB9D20625B01BCEDC43A82B05E3BEF79E2BC0D29CCFF5D`；同上 | 上游 AGPL-3.0 | 不复制、不捆绑、不移植 |
| `src/collector/lightweightSession.ts:60-104` `acSignature` | 注释明确“移植自 `DouyinLiveWebFetcher/ac_signature.py`”；已核对上游 `ac_signature.py` 算法结构对应 | 上游 AGPL-3.0 衍生/移植边界风险 | 不照搬；需要独立实现或取得授权 |
| `src/ui/emoji.js` | 76,950 bytes；SHA-256 `3607384A8B0BC8A060BE86AFAD424494676BA20B9A62318F927DC665701DF296`；头部声明参考 `skmcj/dycast/src/core/emoji.ts`；上游 raw LICENSE 404，GitHub API `license: null` | 无明确许可证 | 不复制映射表/UI 资产；本阶段不开发 GUI |
| `src/proto/douyin.proto.ts` 字段定义 | 注释称参考 dycast / DouyinLiveWebFetcher / DouyinBarrageGrab 等协议观察 | 协议字段来源需保留审计记录 | 独立建模；不复制上游实现代码 |
| Node/Chrome 依赖 | `package.json` 和 `browser.ts` | 与原生 SDK 运行时目标不兼容 | Rust SDK 不依赖 Node/Python/Chromium/外部 JS |

### 9.2 上游核对记录

- `saermart/DouyinLiveWebFetcher`：GitHub API 返回许可证 `AGPL-3.0`，仓库未归档。
- `skmcj/dycast`：GitHub API 返回 `license: null`；访问 `https://raw.githubusercontent.com/skmcj/dycast/main/LICENSE` 返回 HTTP 404；其 `src/core/emoji.ts` 前部表情项与 DyHub `src/ui/emoji.js` 一致。
- DyHub `third_party/douyin-sign/README.md` 只对 `a_bogus.js` 与 `sign.js` 做了 AGPL 声明，未对 `src/ui/emoji.js` 做独立第三方许可证声明。
- 结论：**不能把 DyHub 的 MIT 主许可证解释为对其内所有第三方资产、算法移植和 UI 数据的统一授权。**

---

## 10. 测试审计

### 10.1 现有测试清单

| 文件 | 测试数 | 覆盖内容 |
|---|---:|---|
| `src/collector/liveSession.test.ts` | 3 | 页面崩溃关闭与错误上报、崩溃后迟到帧不恢复 live、已结束终态、主动 stop 不上报崩溃 |
| `src/collector/collector.test.ts` | 4 | live 意外关闭重连、90 秒假死逻辑（测试中使用短阈值）、手动断开取消重连、ended 不重连；使用 `FakeSession` |
| `src/collector/browser.test.ts` | 1 | Chrome profile 目录跨重启复用；未找到 Chrome 时跳过；超时 90 秒 |
| **合计** | **8** | 仅覆盖生命周期和浏览器 profile 的一部分行为 |

### 10.2 缺失测试与门禁风险

当前仓库未看到以下自动化测试：

- `PushFrame` / `Response` / 具体消息的 protobuf 回归；
- gzip 正常帧、截断帧、错误压缩头、错误 payload；
- 心跳发送间隔和 `Response.heartbeatDuration`；
- ACK 的 `needAck`、`logId`、`internalExt` 及失败重试；
- WebSocket 握手失败、异常断开、服务端拒绝、超时；
- 重复消息、空 `msgId`、未知 method、已知消息损坏；
- normalizer 的 Chat、EmojiChat、Gift、Member、Like、Social、RoomUserSeq；
- 用户、财富等级、会员徽章、粉丝团字段；
- Webhook JSON、HMAC 签名、超时、非 2xx、过滤；
- `LightweightSession` 的 cookie jar、签名调用和帧处理；
- 有界队列、背压、Webhook 并发；
- 真实脱敏协议帧 fixture；
- CPU、RSS、延迟、事件完整性基准。

### 10.3 本次执行状态

- **未执行 `npm test`、`npm run typecheck` 或构建。**
- 本报告对测试的描述来自源码清单与 GitHub 文件内容，不代表测试已经通过。
- 新 SDK 不应复制 DyHub 的低测试覆盖；应把“测试门禁不放宽”作为 Phase 2 的硬约束。

---

## 11. Rust SDK 兼容性需求（建议形成规范条目）

### 11.1 协议与状态

- **C-01**：区分用户输入 `web_rid` 与内部 webcast roomId；事件对外 `roomId` 默认使用 `web_rid`，并保留内部 ID 供调试。
- **C-02**：直播状态使用明确枚举（如 `Live`、`Ended`、`Unknown`、`Error`）；状态查询失败不得无条件按直播放行。
- **C-03**：房间解析失败、页面结构变化、风控响应必须产生可诊断错误，而不是静默落入正常连接。
- **C-04**：帧解码必须区分：
  - 未知 method；
  - 已知 method 但 payload 损坏；
  - gzip 错误；
  - Response 结构错误；
  - 空/缺失 `msgId`；
  - ACK 信息缺失。
- **C-05**：64 位 ID 对外使用十进制字符串，避免精度损失。
- **C-06**：`createTime` 统一归一化为毫秒，并记录异常时间值。
- **C-07**：支持服务端 `heartbeatDuration` 与本地配置覆盖；ACK 发送必须有超时、重试和可观测状态。
- **C-08**：维护明确会话状态机：`Connecting -> Live -> Reconnecting -> Closed/Ended/Error/Stopped`，区分离线、手动停止和直播结束。

### 11.2 签名与凭据

- **C-09**：签名必须通过可替换 `SigningProvider` trait/接口注入；核心 SDK 不包含未经授权的第三方签名脚本。
- **C-10**：签名 Provider 需要声明能力、参数版本、失败原因和可观测指标；签名失效时不得伪造成功。
- **C-11**：账号凭据、Cookie、登录态与房间绑定应隔离；同一房间不得被多个账号并发占用。
- **C-12**：匿名连接与登录连接的可用事件能力必须明确暴露；登录态缺失时不得静默承诺礼物等事件完整。
- **C-13**：凭据持久化应提供安全存储选项；默认不得在日志、错误和事件中泄露 Cookie/签名。

### 11.3 事件与 Webhook 兼容

- **C-14**：兼容 DyHub `DanmakuEvent` 字段结构：
  - `id`、`roomId`、`platform`、`type`、`ts`、`receivedAt`、`user`、`data`；
  - 事件类型至少覆盖 `chat`、`gift`、`member`、`like`、`follow`、`room`、`roomStatus`、`unknown`。
- **C-15**：兼容粉丝团字段映射：`clubName -> name`、`level -> level`、`userFansClubStatus -> status`、`anchorId -> anchorId`。
- **C-16**：Webhook 使用完整事件 JSON 字节计算 HMAC-SHA256，并输出：
  `X-DyHub-Signature: sha256=<hex>`。
- **C-17**：保留 `roomId` 精确匹配/`*` 和 `types` 过滤语义；重试、死信和并发限制作为可靠性增强显式配置。
- **C-18**：对未知/损坏消息提供可回放的原始数据或诊断字段，同时不污染稳定事件字段。

### 11.4 可靠性、性能与平台

- **C-19**：事件队列有界，定义满队列策略（阻塞、丢弃最旧、拒绝或采样）和丢弃指标。
- **C-20**：心跳、ACK、重连、假死检测、Webhook 投递均有超时、取消和指标。
- **C-21**：运行时不得强制依赖 Node.js、Python、Chromium 或外部 JS 解释器。
- **C-22**：跨平台 CI 至少覆盖 Windows、macOS、Linux；协议层测试不依赖真实平台或真实直播间。
- **C-23**：真实连接测试只能在自有或获授权直播间执行，并明确区分模拟测试、脱敏 fixture 和真实连接结果。
- **C-24**：性能报告只引用实测数据，并注明硬件、网络、房间负载、事件类型和测量方法。

---

## 12. 风险、阻塞与未验证项

### 12.1 高优先级风险

| 风险 | 说明 | 影响 |
|---|---|---|
| R1 许可证风险 | `a_bogus.js`、`sign.js` 为 AGPL；`acSignature` 为明确的上游移植；`emoji.js` 上游无明确许可证 | 不能直接复制到新 SDK；需授权或独立实现 |
| R2 签名可用性未知 | 未在审计日期做真实连接，未验证签名、UA、Cookie、endpoint 是否有效 | 不能宣称 lightweight 方案当前可用 |
| R3 状态解析脆弱 | 依赖页面 HTML 字段顺序，失败返回 null 后放行 | 可能误判已下播房间或无法连接 |
| R4 错误静默 | gzip、Response、ACK、帧异常、消息体解码失败被吞掉 | 难定位协议漂移，可能静默丢消息或停止 ACK |
| R5 重连缺口 | 初连失败/超时可能不进入自动重连；需实测验证 | 长连接可靠性不满足生产要求 |
| R6 背压缺失 | EventBus/WS/SSE/Webhook 无有界队列与背压指标 | 慢消费者可能导致内存增长或事件丢失 |
| R7 测试不足 | 无协议、gzip、ACK、normalizer、Webhook 自动化回归 | 修复无法被门禁保护 |
| R8 凭据安全 | Cookie 明文 JSON，浏览器 profile 持久化 | 需要重新设计存储与访问控制 |

### 12.2 阻塞项

- **B1：真实连接测试阻塞**——没有取得授权直播间，且本阶段不执行真实平台请求，因此无法验证真实签名、握手、心跳、ACK、上下播和礼物事件。
- **B2：真实协议帧样本缺失**——未取得脱敏真实帧；不能把构造帧或模拟帧冒充真实协议样本。
- **B3：签名授权/许可未解决**——无法把 DyHub 的 AGPL 脚本或其移植实现直接纳入 Rust SDK。
- **B4：性能数据缺失**——没有 CPU、RSS、延迟、事件完整性测量，不能填写真实性能结论。
- **B5：上游 `emoji.js` 许可证不明**——不影响无 GUI 的 Rust SDK，但明确禁止复制该 UI 资产。

### 12.3 明确未验证清单

- 2026-12-29 当天 `a_bogus` / `sign.js` 签名有效性。
- 当前 `webcast100-ws-web-lq.douyin.com` endpoint 可达性。
- 匿名/登录态下礼物、弹幕、进场、点赞、关注、房间统计的完整事件集合。
- 服务端实际下发的心跳间隔、ACK 需求和错误帧行为。
- DyHub 现有测试是否全部通过。
- DyHub README 中的资源占用和连接耗时。

---

## 13. 技术选型 ADR 输入

### 13.1 建议选型

1. **核心协议实现采用 Rust 原生实现**：
   - 原生 WebSocket 客户端；
   - Protobuf 解码；
   - gzip 解压；
   - 原生定时器、取消、重连和指标；
   - 不引入 Node/Python/Chromium 运行时。
2. **浏览器内核不作为新 SDK 主运行时**：
   - 只保留为参考实现或人工授权测试工具；
   - 不把 Playwright/CDP 引入核心库。
3. **签名 Provider 必须可替换**：
   - 定义清晰的 `SigningProvider` 接口和输入/输出结构；
   - 核心仓不默认捆绑 AGPL/未授权脚本；
   - 未配置 Provider 时返回明确错误，不静默退化或伪造连接成功。
4. **协议解码采用严格错误模型 + 原始载荷保留**：
   - 未知 method 进入 `unknown`；
   - 已知 payload 损坏进入结构化错误/诊断事件；
   - 保留必要原始帧或可回放字段，便于 Phase 2 回归。
5. **兼容层优先保证 Webhook 契约稳定**：
   - 先建立 DyHub JSON/HMAC 兼容 fixture；
   - 再增加有界队列、重试、死信和监控，不在未确认前改变事件字段语义。
6. **先做可靠性与测试，再做性能优化**：
   - Phase 1 优先完成连接状态机、错误分类、有限队列、mock WebSocket、gzip/ACK/心跳测试；
   - Phase 2 再比较 CPU/RSS/延迟/完整性，并记录测量条件。

### 13.2 建议的 Phase 2 测试资产

- 脱敏真实协议帧样本集（仅使用自有/授权直播间）；
- `PushFrame` / `Response` / 已知消息 / 未知消息 / 损坏消息 fixture；
- 模拟 WebSocket 服务端，覆盖：
  - 正常握手；
  - gzip 正常与异常；
  - `needAck` 与 `internalExt`；
  - 心跳间隔变化；
  - 服务端主动关闭、网络中断、握手拒绝；
  - 重复消息、空 ID、未知 method；
- 上下播状态切换 fixture；
- Webhook 本地测试服务器，验证原始 JSON、HMAC 和过滤；
- 对比 DyHub 与 Rust 实现的 CPU、RSS、延迟、事件完整性时，必须记录硬件、网络、负载和原始日志。

---

## 14. 关键源码证据索引

以下链接均固定到审计提交 `441276b6cd11262092c1a31868566c8fa4c74a23`。

| 主题 | 证据位置 | 关键行 |
|---|---|---|
| 管道与去重接线 | [`src/index.ts`](https://github.com/ymstar/dyhub/blob/441276b6cd11262092c1a31868566c8fa4c74a23/src/index.ts) | 27-28、38-60、81-85 |
| 去重器 | [`src/pipeline/dedupe.ts`](https://github.com/ymstar/dyhub/blob/441276b6cd11262092c1a31868566c8fa4c74a23/src/pipeline/dedupe.ts) | 7-31 |
| 房间状态解析 | [`src/collector/roomMeta.ts`](https://github.com/ymstar/dyhub/blob/441276b6cd11262092c1a31868566c8fa4c74a23/src/collector/roomMeta.ts) | 25-78 |
| 轻量会话签名与连接 | [`src/collector/lightweightSession.ts`](https://github.com/ymstar/dyhub/blob/441276b6cd11262092c1a31868566c8fa4c74a23/src/collector/lightweightSession.ts) | 42-104、304-375、377-443 |
| 浏览器会话生命周期 | [`src/collector/liveSession.ts`](https://github.com/ymstar/dyhub/blob/441276b6cd11262092c1a31868566c8fa4c74a23/src/collector/liveSession.ts) | 61-136、241-257 |
| 重连与假死 | [`src/collector/collector.ts`](https://github.com/ymstar/dyhub/blob/441276b6cd11262092c1a31868566c8fa4c74a23/src/collector/collector.ts) | 123-126、389-463、465-479 |
| Protobuf 与帧解码 | [`src/proto/douyin.proto.ts`](https://github.com/ymstar/dyhub/blob/441276b6cd11262092c1a31868566c8fa4c74a23/src/proto/douyin.proto.ts) | 17-47、223-319 |
| 事件类型与字段 | [`src/types/events.ts`](https://github.com/ymstar/dyhub/blob/441276b6cd11262092c1a31868566c8fa4c74a23/src/types/events.ts) | 18-127、146-153 |
| 标准化与粉丝团 | [`src/pipeline/normalizer.ts`](https://github.com/ymstar/dyhub/blob/441276b6cd11262092c1a31868566c8fa4c74a23/src/pipeline/normalizer.ts) | 18-68、76-134、140-248 |
| Webhook 契约 | [`src/dispatch/webhook.ts`](https://github.com/ymstar/dyhub/blob/441276b6cd11262092c1a31868566c8fa4c74a23/src/dispatch/webhook.ts) | 43-70 |
| Webhook API 自动连接 | [`src/api/server.ts`](https://github.com/ymstar/dyhub/blob/441276b6cd11262092c1a31868566c8fa4c74a23/src/api/server.ts) | 205-237 |
| 账号存储 | [`src/collector/accountStore.ts`](https://github.com/ymstar/dyhub/blob/441276b6cd11262092c1a31868566c8fa4c74a23/src/collector/accountStore.ts) | 25-65、227-262、291-300 |
| 浏览器内核 | [`src/collector/browser.ts`](https://github.com/ymstar/dyhub/blob/441276b6cd11262092c1a31868566c8fa4c74a23/src/collector/browser.ts) | 114-162、170-245 |
| 第三方签名声明 | [`third_party/douyin-sign/README.md`](https://github.com/ymstar/dyhub/blob/441276b6cd11262092c1a31868566c8fa4c74a23/third_party/douyin-sign/README.md) | 1-26 |
| 测试文件 | [`src/collector/liveSession.test.ts`](https://github.com/ymstar/dyhub/blob/441276b6cd11262092c1a31868566c8fa4c74a23/src/collector/liveSession.test.ts)、[`collector.test.ts`](https://github.com/ymstar/dyhub/blob/441276b6cd11262092c1a31868566c8fa4c74a23/src/collector/collector.test.ts)、[`browser.test.ts`](https://github.com/ymstar/dyhub/blob/441276b6cd11262092c1a31868566c8fa4c74a23/src/collector/browser.test.ts) | 全部 |

---

## 15. 最终审计结论

- **固定版本结论**：`441276b6cd11262092c1a31868566c8fa4c74a23` 即审计时 DyHub `main`，两者无源码差异。
- **架构结论**：DyHub 的 browser/lightweight 双内核可以证明其事件模型和分发层的设计思路，但依赖 Node/Chrome/第三方 JS，不适合作为原生 Rust SDK 的直接运行时。
- **协议结论**：可参考其 `DanmakuEvent`、`roomStatus`、粉丝团、Webhook HMAC 和重连/假死策略；不能照搬其静默错误处理、脆弱状态解析、固定心跳、无背压和无重试 Webhook 实现。
- **许可证结论**：主仓 MIT 不等于全部资产可用；签名脚本为 AGPL，`acSignature` 有明确 AGPL 上游移植风险，`emoji.js` 上游无明确许可证，必须隔离和重新实现。
- **验证状态**：本次是静态审计，**没有真实连接、真实帧、真实性能数据或 DyHub 测试运行结果**。在取得授权直播间、脱敏真实帧、可用签名 Provider 和真实测量数据之前，任何真实协议兼容性结论都必须保持“未验证/阻塞”。
