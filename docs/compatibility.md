# 舟粥电台兼容性需求与验收契约

> 状态：Phase 0 兼容性基线  
> 日期：2026-12-29  
> 基准：`zhouzhou-radio-pig@fe013e8bde036a2dbdb12c4b1bb4e602b8ca2108`、DyHub `441276b6cd11262092c1a31868566c8fa4c74a23`

## 1. 兼容目标

兼容分为三层，必须分别验收：

1. **采集输入兼容**：房间号/直播 URL 的解析、房间身份和直播状态字段。
2. **事件与 Webhook 兼容**：DyHub 入站 JSON、HMAC、chat 归一化，以及 SDK 向宿主输出的稳定事件。
3. **原项目弹幕业务兼容**：指令解析、软优先级、去重、队列/待确认决策和 Webhook 响应。

兼容层不复制宿主歌单、OBS、自动开播或按键状态机。SDK 只提供状态、事件和纯路由结果，由宿主决定是否持久化或触发业务动作。

## 2. 规范性关键词

- **必须**：不满足即视为不兼容或测试失败。
- **应该**：除非有记录在案的理由，否则应满足。
- **可以**：允许实现扩展，不得破坏必须项。

## 3. 房间与直播状态

### C-ROOM-01 房间引用

SDK 必须接受纯数字房间号，以及 `live.douyin.com` 或 `www.douyin.com` URL 中路径末尾的数字房间号；非法 scheme、其他域名、空路径和非数字末段必须返回明确错误。

### C-ROOM-02 标识分离

SDK 必须区分：

- 用户输入/URL 中的 `web_rid`
- `web/enter` 返回的内部 `room_id`
- 主播 `owner_uid`
- WebSocket 查询使用的 `user_unique_id`

禁止使用硬编码 UID 或把 `web_rid` 与内部 `room_id` 混为同一字段。事件对宿主默认输出 `web_rid`；内部 ID 仅在诊断或显式字段中出现。

### C-ROOM-03 直播状态

SDK 必须区分连接生命周期与房间可用性。至少支持：

- `live`
- `ended`
- `unknown`
- `error`

当前保守映射：

- `room.status == 2` → `Live`
- `room.status == 4` → `Ended`
- 顶层 `room_status` → 保留原始值，状态为 `Unknown`
- 缺失、风控页、解析失败或未知枚举 → `Unknown`/明确错误，不得默认 `Live`

禁止使用 `user_count_str == "0"` 推断未开播。`ControlMessage` 值 3 可作为下播信号，但该语义列入待真实样本确认。

### C-ROOM-04 状态迁移

自动重连不得把 `Ended`、`Stopped` 或明确不可恢复错误改回 `Live`。显式停止必须可取消连接、重连等待和心跳任务。

## 4. 原生运行与安全

### C-RUNTIME-01 无强制外部运行时

SDK 和 CLI 的默认运行路径不得强制启动 Node.js、Python、Chromium、Playwright、QuickJS、V8 或任何外部 JS 解释器。HTTP 签名 Provider 可以访问由部署方独立运维的服务，但 SDK 不内嵌或自动安装该服务。

### C-SIGN-01 签名边界

SDK 必须通过 `SigningProvider` 获取签名材料：

- `NativeWebSocketSigningProvider` 在不启动外部运行时的前提下生成当前 WebSocket 签名格式。
- 核心仓不得复制第三方混淆 JS、AGPL 签名实现或来源不明的逆向算法。
- Provider 未配置、被拒绝、响应无效和传输失败必须有不同错误。
- 每次连接/重连都必须重新签名；不得把旧签名成功伪装为可用。
- 日志、错误和事件不得泄露 Cookie、Token、完整签名 URL 或签名服务响应体。

### C-CRED-01 凭据

调用方可以显式注入 Cookie、ttwid 和请求头。CLI 在真实签名连接缺少 ttwid 时会直连 `https://live.douyin.com/` 获取服务器签发的 Cookie，禁止随机生成。获取失败必须返回明确错误，`--no-auto-ttwid` 只适用于受控 mock。`Debug` 输出必须脱敏。SDK 不要求宿主把 Cookie 交给公共签名服务；若 Provider 需要凭据，应由宿主在明确授权与隐私评估后完成。

### C-ROOM-05 凭据持久化边界

本 SDK 默认不持久化 Cookie。宿主若持久化，应自行使用操作系统安全存储或受限权限文件。不同房间、账号的 Cookie 必须隔离，不能静默共享后互相踢下线。

## 5. 协议正确性

### C-PROTO-01 帧与解压

SDK 必须：

- 在解码前拒绝超过配置上限的帧。
- 严格区分 gzip、明文、未知压缩、损坏 gzip、解压超限、Response 损坏。
- 解压失败不得退回原始压缩字节并继续当作有效 Response。
- 解压必须有字节上限，防止压缩炸弹。

### C-PROTO-02 ACK

当 `Response.need_ack == true` 时，SDK 必须发送二进制 `PushFrame`，至少包含：

- 原帧 `log_id`
- `payload_type = "ack"`
- `payload = internal_ext` 的 UTF-8 字节

当前基线取 `Response.internal_ext`。`PushFrame.headers["im-internal_ext"]` 与 Response 值的差异必须在获得真实样本后以显式策略处理，不得未经证据改变默认语义。

### C-PROTO-03 心跳与超时

SDK 必须支持可配置心跳间隔、连接超时、读写/空闲超时和显式停止。默认发送应用层 binary `PushFrame(payload_type="hb")`，同时允许选择 WS PING 模式以进行授权验证。收到 WS Ping 必须回复同载荷 Pong。

### C-PROTO-04 未知与损坏

SDK 必须区分：

- 未知 `payload_type`
- 未知 method
- 已知 method 的损坏 payload
- `Response` 损坏
- 空/缺失 `msg_id`

未知 method 不得中断连接；已知 payload 损坏不得归类为“未知新消息”。两者都应有计数，损坏应可产生结构化诊断事件。

### C-PROTO-05 重连

SDK 必须支持：

- 有上限的指数退避与 jitter
- 最大延迟、可选最大次数和稳定运行后重置
- endpoint 轮换
- 每次重连重新签名与更新时间上下文
- 区分手动停止、明确下播、网络异常和配置错误

## 6. 标准化事件

### C-EVENT-01 稳定事件

SDK 必须至少输出：

- `Chat`：内嵌标准化 `User`、文本、表情标记/emoji ID、事件时间
- 可独立复用的 `User` 模型：稳定字符串 ID、昵称、头像、secUid、财富等级、粉丝团
- `FansClub`：用户、原始事件类型、文本
- `Member`、`Banner`、`RoomStats`、`RoomUserSeq`、`RanklistHourEntrance`、`RoomRank`、`Like`、`Social` 提供[结构化房间动态](./room-events.md)。这些事件不会进入点歌路由。旧版离线解码把 RoomUserSeq 归入 RoomStats，新版区分两个 method，接入方应按新类型匹配。
- `LiveStatus`：状态、原因、前态
- `KnownOpaque`：参考清单内尚未建立稳定字段映射的 method、载荷长度和有界顶层字段摘要
- `Unknown`：参考清单外的新 method 与载荷长度
- `ProtocolError`：method/阶段与脱敏错误

所有事件必须携带稳定事件 ID、房间 ID、事件时间、接收时间和类型。64 位 ID 必须以十进制字符串对外输出。

### C-EVENT-02 用户与粉丝团

必须遵循：

- `id_str` 非空时优先于数值 `id`
- `secUid` 空字符串转缺失
- 粉丝团 `clubName/level/userFansClubStatus/anchorId` 保留
- 未加入粉丝团的全零默认值转 `None`，不伪装为 0 级成员
- `FansclubMessage.type` 保留原始值，未知值不丢弃

### C-EVENT-03 去重

SDK 必须提供有容量和 TTL 的去重。键优先使用服务端消息标识；空 ID 使用内容指纹。重复消息必须不重复输出，但指标中应记录去重数量。

### C-EVENT-04 背压

SDK 事件队列必须有界。队列满时必须产生可观测丢弃/背压信号，不得无界增长。消费者关闭后会话应返回明确 `QueueClosed`/停止结果，而非 panic。

## 7. DyHub Webhook 入站兼容

证据文件：`使用/server/lib/adapters/dyhubWebhook.mjs`、`开发/tests/danmaku.test.mjs`。

### C-WEBHOOK-01 请求体与 HMAC

当配置了 secret 时：

- 必须使用收到的**原始 body 字节**计算 HMAC-SHA256。
- Header 必须匹配 `X-DyHub-Signature: sha256=<hex>`，前缀和十六进制大小写按兼容语义处理。
- 必须使用常量时间比较，长度/编码错误返回未授权。
- JSON 重新序列化后的字节不得用于验签。

未配置 secret 时，原项目测试要求校验返回成功；生产部署应该强制配置 secret，并在启动时输出安全警告。

### C-WEBHOOK-02 JSON 过滤与归一化

必须与下列行为一致：

1. 仅接受对象且 `type == "chat"`；`gift`、`like`、`member` 等返回忽略。
2. 文本取 `data.content`，删除匹配 `\[[^\]]{1,12}\]` 的表情占位，再 `trim`。
3. 清理后为空则忽略；纯表情弹幕不进入路由。
4. `roomId` 转为字符串，缺失时为空字符串。
5. `nick` 取 `user.nickname` 字符串，按 UTF-16 兼容切片最多 40 个代码单元。
6. `badge` 来自 `user.fansClub`；`level` 可转为有限数字时输出 `{name, level}`，否则 `null`。
7. `ts` 取有限数值，缺失/非法时使用接收时刻。
8. `source` 固定为 `dyhub`。

示例：

```json
{
  "type": "chat",
  "roomId": "100000000000001",
  "ts": 1798378000000,
  "user": {
    "nickname": "小A",
    "fansClub": { "name": "", "level": 12 }
  },
  "data": { "content": "排队 晴天[比心]" }
}
```

归一化后文本为 `排队 晴天`，badge 为 `{ "name": "", "level": 12 }`，source 为 `dyhub`。

### C-WEBHOOK-03 响应与错误

- 为保持原项目线协议兼容，未授权与无效 JSON **返回 HTTP 200**，正文分别为 `{ok:false,error:"bad-signature"}` 与 `{ok:false,error:"invalid-json"}`，且不进入路由。
- 非 chat/空文本返回 HTTP 200 与 `{ok:true,ignored:true}`，避免发送方无限重试。
- 成功返回 HTTP 200、`decision` 与可选 `events`，字段保持原项目 camelCase。
- 原项目没有的安全边界由适配层在进入兼容处理器前执行：请求体上限 2 MiB、正文读取超时 5 秒。超限返回 HTTP 413 `{ok:false,error:"request-too-large"}`，超时返回 HTTP 408 `{ok:false,error:"request-timeout"}`；这两类传输保护不属于原项目正常输入契约。
- 服务不得把原始 body 或 secret 写入错误响应/日志。
- 当前 CORS 允许任意来源读取/预检，仅适合本机回环部署；如果未来暴露到非可信网络，必须改为显式来源白名单并重新评估认证边界。

## 8. 原项目弹幕路由兼容

证据文件：`使用/server/lib/danmaku.mjs`、`开发/tests/danmaku.test.mjs`、`使用/server/lib/autoStart.mjs`。

### C-ROUTE-01 指令

文本先 trim 并把连续空白折叠为单空格，然后按顺序匹配：

1. `排队 <非空内容> 盲盒` → `blindbox`
2. `排队 <非空内容>` 且内容不是单独的 `盲盒` → `song`
3. `排<非空内容>` 且不是以 `排队` 开头 → `song`
4. 其他 → `ignored`

值最多 40 个 UTF-16 代码单元。空字符串、`排队 盲盒`、普通聊天均忽略。

### C-ROUTE-02 房间与锁

- 配置 `anchor.roomId` 且输入 `roomId` 非空时，不相等返回 `room-not-allowed`。
- 状态 `locked == true` 时返回 `locked`。
- 这两项在指令解析前执行。

### C-ROUTE-03 三秒重复

同 `(nick, kind:value)` 在 3 秒内重复返回 `duplicate`，不产生事件。去重缓存必须有界；原实现上限 200，Rust 可配置但必须防止无限增长。

### C-ROUTE-04 每人上限

`perUserQueueMax > 0` 时，统计 `queue + pending` 中同昵称条目；达到上限返回 `per-user-cap`。空昵称不触发该上限。

### C-ROUTE-05 重复歌

仅对 `song` 生效，规范化时忽略大小写、空白、常见中英文标点和分隔符：

- `allow`：正常处理
- `reject`：队列或待确认已有同歌时返回 `duplicate-song`
- `notify`：继续处理，在请求 payload 标 `dup: true`

### C-ROUTE-06 自动通过与队列满

自动通过必须同时满足：

- `autoApproveEnabled != false`
- 存在 badge
- `autoApproveLevel < 999`
- `badge.level >= autoApproveLevel`
- 若 `autoApproveFanClubOnly == true`，则 `badge.level > 0`

满足时返回 `auto` 和 `request_auto`；否则返回 `pending` 和 `request_in`。当 `queueMax > 0` 且现有 queue 达到上限时，`request_in.p.full = true`。

### C-ROUTE-07 决策枚举

必须保持：

```text
auto
pending
ignored
duplicate
room-not-allowed
locked
per-user-cap
duplicate-song
```

事件类型至少保持 `request_auto`、`request_in`，请求字段保持 `requestId/nick/badge/kind/value/source/ts/full/dup` 的 camelCase 语义。

### C-ROUTE-08 宿主业务边界

SDK 不执行：

- `approve` / `reject`
- `startNext` / 歌曲播放
- 歌单、待确认队列持久化
- `shouldAutoStart` 所依赖的宿主场次状态机
- OBS、热键或 UI 操作

SDK 可以输出足够的 `LiveStatus`、`startedAt` 候选时间或原始字段，供宿主按现有 `autoStart.mjs` 契约自行决策。

## 9. CLI 与 SDK 输出兼容

### C-CLI-01 实时 JSON

`watch` 必须逐行输出 JSON，至少区分 stdout 事件流与 stderr 诊断日志。每行必须可独立解析；不得混入 tracing 日志或 banner。停止/错误应以退出码和结构化最终报告表示。

### C-CLI-02 脱敏

CLI 帮助、错误和日志不得输出 Cookie、Bearer Token 或完整签名 query。`--cookie` 等参数可能出现在进程列表，文档应推荐环境变量/受限输入，并警告 shell 历史风险。

### C-CLI-03 离线诊断

离线解码/生成帧命令必须明确标记 synthetic/test 输入；CLI 不得把本地 mock 输出描述成真实平台采集结果。

## 10. 验收矩阵

| 验收项 | 方法 | 必须证据 | 当前状态 |
|---|---|---|---|
| 房间 URL/状态映射 | Rust 单元测试 | 2/4/未知/顶层冲突/缺失用例 | 通过 |
| 帧/gzip/ACK 编码 | `douyin-live-proto` 单元测试 | 正常、坏 gzip、炸弹、未知 method、坏已知 payload | 通过 |
| ACK/心跳/断线/重连 | mock WS 集成测试 | 服务端记录发送帧、连接次数、停止行为 | 通过 |
| 重复与背压 | SDK 集成测试 | 重复帧只出一次；队列满指标增加 | 通过 |
| 上下播切换 | mock WS + 房间状态测试 | Live→Ended、Ended 不重连、未知不误判 | 通过 |
| DyHub HMAC/JSON | Rust HTTP 测试 | 原始字节签名、大小写、坏长度、chat-only、表情清理 | 通过 |
| 原项目路由 | Rust 回归 + Node 基线 | 原测试同等决策与事件 | 通过 |
| 原项目 Node 测试 | `node --test 开发/tests/danmaku.test.mjs` | 原始测试输出 | 通过 |
| 脱敏真实帧 | 授权房间采集 | 采集日期、授权说明、脱敏记录、原始字节哈希 | **阻塞：无样本** |
| 真实连接 | 自有/授权房间 + 合法 Provider | 2026-12-29 `<web-room-id>` release 短测：63 帧、134 条消息、60 次 ACK、3 次 binary 心跳、0 协议错误、0 重连 | **有限实测通过**；原始观众数据未入库 |
| DyHub/Rust 性能 | 固定环境和负载 | CPU/RSS/延迟/完整性原始数据 | **阻塞：无真实环境** |
| 三平台 CI | GitHub Actions/等价环境 | Windows/macOS/Linux 实际日志 | 待建立并执行 |

任何失败都必须修复实现或明确标记阻塞；不得删除断言、放宽门禁、把 mock 结果改名为真实结果，或预填“通过”。

## 11. 兼容性风险与回滚

1. **签名失效**：Provider 返回拒绝或 WS 握手失败时保留明确错误和有限重试；不得回退到内嵌 JS。
2. **字段漂移**：未知 method 保留诊断，已知 payload 损坏发 `ProtocolError`，避免静默丢弃。
3. **状态误判**：无法判定保持 `Unknown`；宿主可配置是否允许 Unknown 尝试连接。
4. **Webhook 重复**：HMAC 通过后仍可能重试；路由 3 秒去重与事件 ID 去重共同防护。
5. **Webhook 版本差异**：若未来 DyHub 更改字段或签名，应新增版本化适配器，不破坏 `dyhub` 现有契约。
6. **回滚**：在宿主集成前保留旧适配器；SDK 以独立进程/CLI 运行时可通过关闭 webhook 源并切回原适配器回滚，不修改宿主业务数据格式。

