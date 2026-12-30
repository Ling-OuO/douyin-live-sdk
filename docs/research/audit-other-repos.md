# 四个补充参考仓库源码审计报告

> 审计日期：2026-12-29（UTC）  
> 审计范围：`jwwsjlm/douyinLive`、`adseng/dy-comment-cast`、`chuanyue98/douyin-live-toolkit`、`lulajax/DouyinLiveJava` 的房间解析、认证与签名、WebSocket、Protobuf、gzip、心跳、ACK、断线重连、粉丝团字段、下播判断、测试与许可证  
> 结论边界：本报告只依据固定版本的公开源码、仓库元数据和作者文档；未运行这些仓库的构建或测试，未连接真实直播间，也未采集性能数据。

## 1. 审计结论

1. **`jwwsjlm/douyinLive` 是四仓中最接近生产级状态机的实现，适合作为可靠性设计的主要参照。** 它包含 `web/enter` 与直播页状态探测、`im/fetch` 动态握手、Web/PC 协议画像、原生 gzip 限额、握手心跳协商、`PushFrame` 头优先的 ACK、指数退避重连、连续离线确认和结构化状态码。但它内嵌了来源风险很高的 `webmssdk.js`，并实现了逆向原生签名；根目录 MIT 不能自动消除第三方代码和算法来源风险。
2. **`adseng/dy-comment-cast` 只适合用来理解最小连接流程，不适合作为可靠性基线。** 它用 `user_count_str === "0"` 推断未开播，存在明显误判；gzip、重连、心跳和未知消息均缺少边界控制；收到下播控制消息后仍会按固定 3 秒无限重连。其 `lib/sign.js` 是平台混淆代码，仓库没有根 `LICENSE`。
3. **`chuanyue98/douyin-live-toolkit` 的字段归一化和可观测性最丰富，但受 AGPL-3.0 与 Python/V8/Linux 运行时约束。** 它明确把未加入粉丝团的全零默认值归一为缺失，保留 `RoomUserSeq` 的双计数，并对未知 method 做计数与限量原始转储；但 WebSocket 心跳使用 WS PING opcode 携带序列化 `PushFrame`，与其余三仓的应用层二进制帧不同，且没有解压上限。
4. **`lulajax/DouyinLiveJava` 最适合参考“签名服务 Provider”契约与礼物连击聚合。** 仓库明确不包含平台签名算法，通过 HTTP `/sign` 和 `/status` 将签名、WSS URL、请求头和心跳提示外部化；`GiftComboAggregator` 用 `groupId`、`repeatEnd`、超时和断线 flush 实现一次入账。但客户端本身没有自动重连、连接超时或活跃度 watchdog，gzip 失败会静默返回压缩数据，且 `.env.example` 提交了形似真实凭据的非占位 RapidAPI Key。
5. **四仓均不能证明当前抖音协议仍有效，也不足以直接定义 Rust SDK 的最终协议语义。** 关键分歧包括：`ControlMessage` 的结束字段在 Go 依赖中名为 `action`、在另外三仓 schema 中名为 `status`；心跳存在 binary `hb` 与 WS PING 两种做法；ACK 存在 `PushFrame` 头和 `Response.internal_ext` 两种来源；`web/enter.status` 的 `2/3` 语义只有 Toolkit 作者文档明确声明。上述项目必须由授权直播间脱敏样本与模拟服务端回归测试确认。

## 2. 审计基线与取证方式

### 2.1 固定版本

| 仓库 | 默认分支 | 审计 Commit SHA | 最后提交（UTC） | 审计时 Stars / Forks / Open Issues | 根许可证 | 审计时维护判断 |
|---|---:|---|---:|---:|---|---|
| `jwwsjlm/douyinLive` | `main` | `c79f2ee64603141f8aa1b47d93b7d8a05037a0c0` | 2026-12-08 06:08:21 | 614 / 148 / 1 | MIT | 活跃，未归档 |
| `adseng/dy-comment-cast` | `master` | `31c89a77d1d16c7d0eab45ed6c1a1e04b8c133b2` | 2026-05-26 02:30:01 | 4 / 0 / 0 | GitHub 未识别 | 弱维护，实验项目 |
| `chuanyue98/douyin-live-toolkit` | `main` | `4b4b7c1e09adf7e8a62b232f2768484836f070f7` | 2026-07-26 07:35:09 | 15 / 2 / 0 | AGPL-3.0 | 维护中，未归档 |
| `lulajax/DouyinLiveJava` | `main` | `b812242787ae9b5f4bbbf4e2239e4eec43318119` | 2026-07-14 11:18:24 | 22 / 3 / 0 | MIT | 低活跃，未归档 |

Stars、Forks 和 issue 数量是审计时点的 GitHub API 快照，会继续变化。

### 2.2 网络限制与替代取证

- 本机访问 `github.com:443` 时 `git clone` / `git ls-remote` 超时，**没有取得四个仓库的完整 Git clone**。
- 实际通过 `api.github.com` 核实仓库元数据、默认分支 HEAD SHA、提交时间和近期提交历史，再从 `codeload.github.com` 下载对应默认分支 HEAD 的 ZIP 并解压。
- 快照目录不含 `.git`，因此中间提交信息来自 GitHub API，不能在本地执行 `git log` 或重建 commit tree；HEAD 绑定依赖下载时点与 API 元数据相互印证，而不是本地对象哈希校验。
- 源码快照位于：
  - `<workspace>\references\douyinLive-snapshot\douyinLive-main\`
  - `<workspace>\references\dy-comment-cast-snapshot\dy-comment-cast-master\`
  - `<workspace>\references\douyin-live-toolkit-snapshot\douyin-live-toolkit-main\`
  - `<workspace>\references\DouyinLiveJava-snapshot\DouyinLiveJava-main\`
- 原始归档位于 `<workspace>\references\archives\`：
  - `jwwsjlm__douyinLive.zip`
  - `adseng__dy-comment-cast.zip`
  - `chuanyue98__douyin-live-toolkit.zip`
  - `lulajax__DouyinLiveJava.zip`

### 2.3 未执行项与测试资产盘点

| 仓库 | 发现的原生测试文件 | 审计动作限制 |
|---|---:|---|
| `jwwsjlm/douyinLive` | 41 个 `*_test.go` | 未执行 `go test` / 构建，未发起网络请求 |
| `adseng/dy-comment-cast` | 0 个 JS/TS 测试文件；`package.json` 虽有测试脚本，但快照中不存在 `scripts/*.test.mjs` | 未执行构建/测试 |
| `chuanyue98/douyin-live-toolkit` | 16 个 `test_*.py` | 未安装依赖，未执行 pytest |
| `lulajax/DouyinLiveJava` | 0 个 `*Test.java` | 未执行 Maven/Gradle 构建或测试 |

本报告不把“仓库内存在测试文件”视为测试通过，也不把作者 README 中的实测描述视为本次复验结果。

## 3. 最近提交与维护时间线

### 3.1 `jwwsjlm/douyinLive`

| 时间（UTC） | 近期变化 |
|---|---|
| 2026-12-08 | 最新提交，移除 PC 房间状态画像中的 WOW64 |
| 2026-12-06 | 增加多账号 CLI 网关 |
| 2026-11-30 | 优化解码、转发与房间探测性能 |
| 2026-10-23 | issue #71 相关签名状态 API 与状态模型 |
| 2026-09-30 | 增加离线轮询、刷新会话与房间发现能力 |

判断：四仓中唯一在 2026 年末仍持续做协议与可靠性迭代的项目，且测试文件最多。其 README 明确不承诺礼物和所有字段始终完整，因此仍不能把其行为当作平台契约。

### 3.2 `adseng/dy-comment-cast`

| 时间（UTC） | 近期变化 |
|---|---|
| 2026-05-26 | 更新文档 |
| 2026-05-25 | 初始实现、房间解析、人数统计与签名接入 |

判断：约 7 个月无更新，仓库体量很小且没有根许可证与可发现的测试文件，适合作为反面风险检查清单，不宜直接作为长期基线。

### 3.3 `chuanyue98/douyin-live-toolkit`

| 时间（UTC） | 近期变化 |
|---|---|
| 2026-07-26 | 合并 UX 改进 |
| 2026-07-14 | 大量采集能力、未知消息原始转储、商品与榜单事件、测试与存储模型扩展 |

判断：仍处于个人研究型工具阶段，但 2026-07 有集中开发和测试投入。维护者对 `sign.js` / `a_bogus.js` / proto 的来源披露较清楚，代价是仓库整体采用 AGPL-3.0。

### 3.4 `lulajax/DouyinLiveJava`

| 时间（UTC） | 近期变化 |
|---|---|
| 2026-07-14 | 最新提交，移除 README 中的微信联系方式；同期增加多路匿名连接示例 |
| 2026-07-05 | 文档与配置更新 |
| 2026-06-24 | 增加英文 README，并切换到 RapidAPI 签名网关 |

判断：代码结构清晰、更新频率较低。其“外部签名服务”定位有利于许可证隔离，但客户端连接可靠性仍很基础。

## 4. 许可证、来源与安全矩阵

| 仓库 / 对象 | 仓库声明 | 审计发现 | 本项目处理建议 |
|---|---|---|---|
| `douyinLive` 作者编写的 Go/文档 | 根 `LICENSE` 为 MIT，版权标注 2025 “今晚打打” | GitHub API 识别为 MIT | 可阅读设计思路；如直接复用实质代码，需逐文件保留版权/许可并确认第三方边界 |
| `douyinLive/jsScript/webmssdk.js`（485,190 字节） | 位于 MIT 仓库内 | 文件头明确写 `extracted from douyin webmssdk.es5.js`、`Modified by @hua0512`，是平台混淆 JS 的抽取修改版 | **禁止复制、内嵌或随 SDK 分发**；根 MIT 不能证明其有权再许可该文件 |
| `douyinLive/internal/webcastsign/native.go`、`sign/ab_sign.go` | 位于 MIT 仓库内 | 注释与差分测试表明实现依赖对 `webmssdk.js` 的插桩/逐字节对照及逆向算法 | 不移植；如未来考虑自研本地 Provider，须单独做来源与授权审查 |
| `douyinLive` 依赖 `douyinlive-proto v0.1.3`、`Tikhub` 等 | Go module 依赖 | 本次未对依赖仓库逐一审计其 schema 与第三方文件来源 | 进入 SBOM 与依赖许可证审查；不整包复制其 proto 定义 |
| `dy-comment-cast` 整体 | 根目录无 `LICENSE`；仅 `package.json` 写 `"license": "ISC"` | 无完整许可证文本，且包含来源不清的混淆脚本，不能视为可安全复用的标准 ISC 项目 | 不复制实现或协议文件 |
| `dy-comment-cast/lib/sign.js`（370,070 字节） | 位于 ISC 字段所在仓库 | 含 `window.byted_acrawler`、`crawler`、`1.0.0.53` 等平台混淆代码；`docs/声明.md` 称感谢前辈贡献 `sign.js` 并“如有侵权，联系删除” | **禁止复制或执行**；授权链不明 |
| `dy-comment-cast/proto/douyin.proto` | 位于无根许可证仓库 | schema 来源未单独说明 | 仅可作为公开协议字段交叉对照，不整文件照搬 |
| `douyin-live-toolkit` 整体 | 根 `LICENSE` 为 AGPL-3.0 | `NOTICE.md` 明确 vendor 代码来自 `saermart/DouyinLiveWebFetcher`，包括 `sign.js`、`a_bogus.js`、`douyin.proto`、生成代码 | 未经 AGPL 合规策略不得合入专有宿主；本阶段只提炼协议事实，不复制代码 |
| `douyin-live-toolkit` 的签名 JS 与 proto | AGPL-3.0，另有上游权属问题 | AGPL 只说明该仓库的分发条款，不能自动证明其中混淆 JS 的原始授权完整 | 即使未来接受 AGPL，也要先确认上游第三方脚本权属 |
| `DouyinLiveJava` 作者编写的 Java/文档 | 根 `LICENSE` 为 MIT，版权标注 2026 contributors | README 明确声明仓库不含平台签名算法实现 | 可参考 Provider 契约与事件聚合设计；直接复用代码时保留 MIT 声明 |
| `DouyinLiveJava/client/src/main/proto/douyin.proto` | 位于 MIT 仓库内 | 含 63 个 message，package 为 `BarrageIdeaDouyin.WebcastProtocol.Protobuf`，文件未说明原始来源 | 不假定根 MIT 自动覆盖全部 schema；只作为字段对照证据 |
| `DouyinLiveJava/.env.example` | 配置模板 | 含 59 字符、非占位值的 `RAPIDAPI_KEY`，注释称“仅供临时测试”；本报告不复述具体值 | **按疑似凭据泄露处理**：维护者应撤销/轮换；本项目不得使用该 Key，并启用 secret scanning |

说明：以上是工程合规判断，不构成法律意见。任何直接代码复用都应在合入前完成单独来源确认。

## 5. 四仓源码审计

### 5.1 `jwwsjlm/douyinLive`

#### 5.1.1 总体链路

主要证据：

- `references/douyinLive-snapshot/douyinLive-main/room_info.go`
- `references/douyinLive-snapshot/douyinLive-main/websocket_connection.go`
- `references/douyinLive-snapshot/douyinLive-main/websocket_signer.go`
- `references/douyinLive-snapshot/douyinLive-main/message_decode.go`
- `references/douyinLive-snapshot/douyinLive-main/heartbeat.go`
- `references/douyinLive-snapshot/douyinLive-main/reconnect.go`
- `references/douyinLive-snapshot/douyinLive-main/live_status.go`
- `references/douyinLive-snapshot/douyinLive-main/live_status_api.go`

流程为：获取 `ttwid` / Cookie 上下文 → 查询直播页或带 `a_bogus` 的 `web/enter` → 通过 `/webcast/im/fetch/` 预取游标、`internal_ext` 和动态 `pushServer` → 生成 WebSocket `signature` → 连接 `/webcast/im/push/v2/` → 解析 `PushFrame` / gzip / `Response` → 必要时 ACK、发送心跳、分发事件并轮询直播状态。

#### 5.1.2 房间解析与直播状态

- `room_info.go:245-257` 支持从 `web/enter` 的 `data.data.0.status` / `data.room.status` 读取状态；`room_info.go:615-642` 的直播页解析也把 `status == 2` 视为直播中。
- `live_status_api.go` 定义五态：`online`、`offline`、`account_no_room`、`unknown`、`not_found`。空响应、风控页和解析失败返回 `unknown`，不会误判成未开播或不存在。
- `live_status.go:10-20` 的 `liveStatusGuard` 要求连续两次离线结果才确认关闭，单次异常或离线不立即终止会话；重新确认在线会清零计数。
- `constants.go:22` 的在线状态轮询周期为 30 秒；读错误路径也会先探测状态，避免把普通断线误判成下播。
- `message_decode.go:141-154` 单独解析 `WebcastControlMessage`；当其 `action == 3` 时设置离线并结束采集。

评价：状态模型明显优于其他三仓，可直接转化为 Rust 的 `LiveStatus` 枚举与“控制消息 + 状态查询双通道确认”设计。但 `web/enter.status` 与 `ControlMessage` 字段语义仍需独立样本确认。

#### 5.1.3 签名与凭据边界

- WebSocket 侧通过内部 `websocketSigner` 接口隔离 `local` 与 `tikhub`：`Sign` 接收 `roomID`、`userUniqueID`、`userAgent`，并允许准备会话画像、刷新 UA、关闭资源和切换兼容实现。
- 本地路径先把 13 个字段规范为 `X-MS-STUB` 的 MD5，再由原生 Go `internal/webcastsign` 计算签名；握手失败时可按会话延迟启用 Goja 执行内嵌 `webmssdk.js`。
- HTTP 房间接口使用独立 `AbSign` 计算 `a_bogus`，文档称其为 SM3 + RC4 的原生实现。
- 另有 TikHub 在线 Provider，但 Token、请求网络策略和 Provider 失败语义是本地实现之外的独立风险面。

评价：Provider 分离和“不同签名用途分开处理”值得借鉴；本地逆向算法、内嵌混淆 JS 和 Goja 回退均不应进入本项目默认实现。

#### 5.1.4 WebSocket、gzip、心跳与 ACK

- `constants.go` 配置连接超时 10 秒、WebSocket 写超时 5 秒、读超时 70 秒、单条 WS 帧上限 16 MiB、gzip 解压上限 32 MiB。
- `message_decode.go` 根据 `PushFrame.Headers` 区分 gzip 与明文路径；gzip 初始化、读取、校验和、超限错误会显式返回，不会把坏压缩帧伪装为 protobuf 错误。
- ACK 使用原 `PushFrame.log_id`，优先回显 `PushFrame.Headers["im-internal_ext"]`，缺失时才回退 `Response.internal_ext`。源码注释称抓包中两者 `first_req_ms/seq` 存在系统性差异。
- 需要额外注意：当前实现只要 header 中存在非空 `im-internal_ext` 就会发送 ACK，并未在该分支再次要求 `response.NeedAck == true`。Rust 实现应明确采用 `need_ack && (header ?? response.internal_ext)` 还是兼容“header 即应 ACK”，并用样本回归。
- 心跳是应用层二进制 `PushFrame(payload_type="hb")`；先读取握手响应头 `Handshake-Options: ping-interval`，再接受 `Response.heartbeat_duration`，低于 10 秒时钳制为 10 秒。

#### 5.1.5 重连与消息处理

- 默认最多重连 5 次，基础延迟 1.5 秒，指数退避至 60 秒，并叠加最多 1.2 秒 jitter；1007/1008 等明确不可恢复关闭码不重试。
- 重连时刷新 UA、HTTP 上下文、房间信息和签名，而不是机械复用旧 URL；部分高失败场景会强制重建 HTTP 客户端。
- 可订阅原始 `LiveMessage`；已覆盖 Chat、Gift、Like、Member、Social、RoomUserSeq、Fansclub、Control、RoomStats、RoomMessage、RoomRank、Battle、Emoji 等 method。未知业务结构可通过原始消息观察，控制消息单独解析。
- 仓库的标准化重点在连接与原始事件；User/FansClub 的完整业务归一化仍主要留给消费层，未提供本项目所需的稳定 `Chat/User/FansClub` 公共模型。

### 5.2 `adseng/dy-comment-cast`

#### 5.2.1 总体链路

主要证据：

- `references/dy-comment-cast-snapshot/dy-comment-cast-master/src/room.ts`
- `references/dy-comment-cast-snapshot/dy-comment-cast-master/src/danmaku.ts`
- `references/dy-comment-cast-snapshot/dy-comment-cast-master/src/message-parser.ts`
- `references/dy-comment-cast-snapshot/dy-comment-cast-master/src/signature.ts`

流程为：请求首页取 `ttwid` → 请求直播页并携带随机 `msToken`、固定样式 `__ac_nonce` → 调 `web/enter` 获取 `enter_room_id` → Node `vm` 执行 `lib/sign.js` → 连接单 host `/webcast/im/push/v2/` → 同步 gunzip、解析、ACK、打印事件。

#### 5.2.2 房间状态、签名与连接

- `room.ts:74` 仅用 `user_count_str === "0"` 推断 `isLive`，忽略响应中的 `status`。无人观看但仍在播、字段缺失、历史计数或字符串格式变化均可能误判。
- 每次解析随机生成 `user_unique_id`；`web_rid` 与 `enter_room_id` 有区分，但房间解析失败即抛错，没有状态码、重试分类或会话持久化。
- `signature.ts` 通过 `vm.createContext` / `runInContext` 加载 370 KB 混淆 `sign.js` 并调用 `get_sign`，运行时依赖 Node。
- `danmaku.ts` 固定单 host；`gunzipSync(frame.payload)` 无魔数判断、无压缩后/解压后大小限制；任何异常只记录日志。

#### 5.2.3 心跳、ACK、重连与事件

- 建连后立即发送并每 5 秒发送应用层二进制 `PushFrame(payload_type="hb")`；45 秒无成功解码帧触发 watchdog 重连。
- 仅在 `needAck` 为真时发送 ACK，内容取 `Response.internal_ext`，不检查 `PushFrame` 头。
- 断线固定 3 秒后重连，无退避、无最大次数；`ControlMessage.status == 3` 只打印“直播间已下播”，不设置终止标志，也不停止重连。
- 支持 Chat、Gift、Like、ChatLike、Member、Social、Fansclub、RoomStats、RoomUserSeq、Control；未知 method 仅打印。
- `User` 标准化只有昵称，不含粉丝团画像；`FansclubMessage` 只保留消息级 `content`。礼物直接读取 `comboCount/repeatCount/totalCount`，没有连击结算去重。

### 5.3 `chuanyue98/douyin-live-toolkit`

#### 5.3.1 总体链路

主要证据：

- `references/douyin-live-toolkit-snapshot/douyin-live-toolkit-main/src/douyin_live_toolkit/room.py`
- `references/douyin-live-toolkit-snapshot/douyin-live-toolkit-main/src/douyin_live_toolkit/signer.py`
- `references/douyin-live-toolkit-snapshot/douyin-live-toolkit-main/src/douyin_live_toolkit/ws_client.py`
- `references/douyin-live-toolkit-snapshot/douyin-live-toolkit-main/src/douyin_live_toolkit/dispatcher.py`

流程为：从直播首页取 `ttwid` → 从 `www.douyin.com` 取 `__ac_nonce` 并纯 Python 计算 `__ac_signature` → 用直播页正则提取 `roomId` → `web/enter` 携带 `a_bogus` 查询详情 → MiniRacer/V8 生成 WS `signature` → 单 host 连接 → gzip、ACK、分发与落库。

#### 5.3.2 房间解析、状态与签名

- `room.py` 从直播页 HTML 正则 `roomId\"...` 提取房间号；页面改版即失败，无结构化兜底。
- `web/enter` 最多尝试 6 次、每次失败等待 0.5 秒；README 明言 `a_bogus` 成功率并非 100%。
- `README.md:201-205` 记录作者观察：`web/enter.status == 2` 为直播中、`3` 为已下播，并称上游 `0/2` 注释已过时；`0/1/4/5` 尚未枚举。这是四仓中对该字段最明确的文档说明，但本次未实机复验。
- `signer.py` 依赖 `mini-racer` 内嵌 V8 执行 vendor `sign.js` / `a_bogus.js`；`pyproject.toml` 要求 Python `>=3.12,<3.14`，且 `[tool.uv] environments = ["sys_platform == 'linux'"]`。
- README 记录“2026 年起匿名会话通常收不到礼物、需登录 Cookie”，并称弹幕/进场/点赞/粉丝团等级等仍可匿名收到。该说法是作者文档观察，必须用授权账号独立验证。

#### 5.3.3 WebSocket、gzip、心跳与重连

- 每次连接生成新的随机 `user_unique_id` 与签名，但 resolver 缓存 `room_id/ttwid/__ac_nonce`；重连不会自动重新探测房间状态。
- 单 host `/webcast/im/push/v2/`；`gzip.decompress(package.payload)` 强制解压且无大小、嵌套或畸形输入限制。
- ACK 仅在 `response.need_ack` 为真时发送，payload 取 `response.internal_ext`，不检查 `PushFrame` 头。
- 心跳线程每 5 秒构造 `PushFrame(payload_type="hb")` 后以 `websocket.ABNF.OPCODE_PING` 发送，即**WS PING 控制帧内塞入 protobuf 心跳载荷**；其余三仓均发送应用层 binary 帧。该差异是高风险待验证项，不能直接定稿为 Rust 默认行为。
- 重连默认固定等待 5 秒，可配置最大次数（默认无限）；无 stale watchdog，无指数退避；收到 `ControlMessage.status == 3` 后设置 `live_ended=True` 并停止重连。

#### 5.3.4 事件、字段归一化与可观测性

- 路由覆盖 Chat、Gift、Like、Member、Social、RoomUserSeq、RoomStats、Fansclub、Control、PK、商品变化、直播带货、榜单、房间消息、通用文本、Emoji、灯牌等。
- `dispatcher.py:36-48` 的 `_user_profile` 提取 `user_level`、`fans_club_level`、`fans_club_name`、`sec_uid`，并把未加入粉丝团时的全零默认值转为 `None`。
- `RoomUserSeq` 同时保留当前 `total` 与累计 `total_pv_for_anchor`，避免把累计值误当在线人数。
- 未知 method 会计数；按 method 对原始 payload 做上限采样转储（默认每 method 50 条），有利于后续生成脱敏回归样本。
- 代码与测试资产体现较完整的 schema 字段覆盖，但测试执行情况本次未验证。

### 5.4 `lulajax/DouyinLiveJava`

#### 5.4.1 总体链路

主要证据：

- `references/DouyinLiveJava-snapshot/DouyinLiveJava-main/client/src/main/java/com/douyinlive/http/SignProvider.java`
- `references/DouyinLiveJava-snapshot/DouyinLiveJava-main/client/src/main/java/com/douyinlive/http/SignClient.java`
- `references/DouyinLiveJava-snapshot/DouyinLiveJava-main/client/src/main/java/com/douyinlive/DouyinLiveClient.java`
- `references/DouyinLiveJava-snapshot/DouyinLiveJava-main/client/src/main/java/com/douyinlive/websocket/DouyinWebSocketClient.java`
- `references/DouyinLiveJava-snapshot/DouyinLiveJava-main/client/src/main/java/com/douyinlive/mapper/MessageRouter.java`
- `references/DouyinLiveJava-snapshot/DouyinLiveJava-main/client/src/main/java/com/douyinlive/mapper/GiftComboAggregator.java`

流程为：调用外部签名服务的 `/sign`（传 `liveId` 或 `roomId`、可选 Cookie）→ 获取 `wssUrl`、headers、roomId/title、heartbeat 提示 → Java-WebSocket 连接 → 应用层心跳 → `PushFrame` → `tryGunzip` → `Response` → ACK → 路由事件。`/status` 支持按 `uid` 或 `secUid` 查询直播状态和 `roomId`。

#### 5.4.2 Provider 契约

- `SignProvider` 支持 RapidAPI 网关与自建/本地 HTTP 服务；RapidAPI 路径为 `/api/v1/douyin/sign` 与 `/api/v1/douyin/sign/status`，自建为 `/sign` 与 `/status`。
- `SignClient` HTTP connect timeout 为 10 秒、单请求 timeout 为 20 秒；返回 `wssUrl`、请求头、room 元数据及 heartbeat。
- 仓库明确不实现平台签名算法，并提醒签名 URL 有时效、断线重连应重新请求。
- 这一契约可作为 Rust `SignProvider` 的外部 HTTP Provider 参考，但需要补齐错误分类、密钥脱敏、重试预算、URL/header 校验和版本化响应模型。

#### 5.4.3 连接、gzip、心跳与 ACK

- Java-WebSocket 构造传入连接超时 0（无显式连接超时）；无自动重连、无业务静默 watchdog、无状态确认，断线后由调用方重新签名并连接。
- `HEARTBEAT = {0x3a, 0x02, 0x68, 0x62}`，即序列化后的 `PushFrame(payload_type="hb")`；建连即发，之后按 Provider `heartbeat.intervalMs`（缺省 10 秒）发送。
- Provider 响应模型含 `heartbeat.payloadHex`，但 `DouyinLiveClient.connect()` 只读取 `intervalMs`，`payloadHex` 被忽略，说明“服务端可下发心跳载荷”的契约尚未完整实现。
- ACK 仅在 `response.getNeedAck()` 为真时发送，payload 为 `response.getInternalExt()`，不回显 `PushFrame` header。
- `GzipUtil.tryGunzip` 先看 gzip 魔数；若解压过程中发生 `IOException`，却返回原始压缩字节。这会把压缩损坏转换为后续误导性的 protobuf 解析错误；同时没有解压大小上限。

#### 5.4.4 事件、粉丝团与礼物连击

- 路由覆盖 Chat、Gift、Member、Like、Social、Fansclub、RoomUserSeq、RoomStats、Control、RoomRank、EmojiChat、RoomMessage 及 Unknown；单条解析异常通过 `onError` 上报。
- proto 中存在 `User.FansClub`、`FansClubData`，但 `DouyinUser` 与 `MessageRouter.user()` 未映射粉丝团等级或团名，属于 schema 已有、事件层未暴露的缺口。
- `GiftMessage` 保留 `repeatCount`、`comboCount`、`repeatEnd`、`groupId`。`GiftComboAggregator` 按 `groupId` 缓存进行态，`repeatEnd == 1` 时立即结算；10 秒未结算按最新进行态补发；断线时 `flushAll()` 兜底。
- 该聚合模型值得借鉴，但必须用重复消息、乱序、缺失 `repeatEnd`、重连补发和 `groupId == 0` 样本验证“恰好一次入账”。
- `ControlMessage.status == 3` 只发出 `ControlEvent`，不主动断开或停止连接。

## 6. 协议差异矩阵

| 能力 | `douyinLive`（Go） | `dy-comment-cast`（TS） | `douyin-live-toolkit`（Python） | `DouyinLiveJava` | 对 Rust SDK 的含义 |
|---|---|---|---|---|---|
| 房间身份 | 区分 `web_rid`、`room_id`、push ID | `web_rid` → `enter_room_id` | `live_id` → HTML 正则 `roomId` | Provider 接受 `liveId` 或 `roomId` | 身份类型分开建模，禁止用一个 `String room` 混用 |
| 房间解析 | `web/enter` + 直播页回退 | 首页 `ttwid` + 直播页 + `web/enter` | 首页/验证 Cookie + HTML 正则 + `web/enter` | 委托外部 Provider | 结构化响应优先，HTML 只作可选回退 |
| 状态模型 | `online/offline/account_no_room/unknown/not_found`；连续两次离线确认 | `user_count_str != "0"`，不可靠 | README 记录 `2=live, 3=offline`；其他值未枚举 | Provider `/status` 返回 `live/roomId` | 至少建模 `Unknown/Live/Offline/NoRoom/Ended`；缺字段不能判离线 |
| HTTP 签名 | 原生 `a_bogus`；`web/enter`、`im/fetch` 使用 | 随机 `msToken` + 固定样式 `__ac_nonce`；无 `a_bogus` | Python `__ac_signature` + MiniRacer `a_bogus`，6 次重试 | 委托签名服务 | 将 HTTP 签名与 WS 签名分开抽象；失败原因可观测 |
| WS 签名 | 13 字段 MD5 + 原生/Goja，或 TikHub | Node VM 执行 `sign.js` | MiniRacer 执行 vendor `sign.js` | 外部 `/sign` | 默认只保留 Provider 接口与 HTTP Provider，不捆绑脚本 |
| WS 入口 | 先 `/im/fetch/` 取动态 `pushServer/cursor/internal_ext` | 单固定 host，直接 `push/v2` | 单固定 host，直接 `push/v2` | Provider 直接给 `wssUrl` | 支持动态握手与直连两种 Provider 输出，并记录来源 |
| ACK | header `im-internal_ext` 优先，缺失回退 Response；当前 header 分支未二次检查 `NeedAck` | `NeedAck` 时回 `Response.internal_ext` | `NeedAck` 时回 `Response.internal_ext` | `NeedAck` 时回 `Response.internal_ext` | 默认 `NeedAck && (header ?? response)`，用双来源样本验证 |
| 心跳 | 应用层 binary `hb`；握手 `ping-interval` / `heartbeat_duration`，最低 10s | 应用层 binary `hb`；建连即发，每 5s | WS **PING opcode** 携带 `PushFrame(hb)`，每 5s | 固定 binary `hb` 字节；建连即发，间隔取 `intervalMs` 或 10s | 心跳机制、载荷、间隔都配置化；默认 binary `hb` 仍需实机确认 |
| gzip | 按 PushFrame header 分支；错误显式返回；解压上限 32 MiB | 强制同步 gunzip；无上限 | 强制 gunzip；无上限 | 魔数存在但解压失败时回原始压缩字节；无上限 | 严格区分 plain/gzip/corrupt/oversize，错误不得静默降级 |
| 断线重连 | 默认 5 次、1.5s 指数退避至 60s + jitter；刷新上下文与签名 | 固定 3s，无上限 | 固定 5s，可配最大次数，默认无限；重签但缓存房间信息 | 无自动重连 | 指数退避 + jitter + 上限 + 每次重签/刷新；区分不可重试 close code |
| 下播判断 | `Control.action == 3` 立即离线；另有状态轮询与双确认 | `Control.status == 3` 仅打印，仍会重连 | `Control.status == 3` 设置 `live_ended` 并停止 | `Control.status == 3` 仅发事件 | 控制事件只作触发信号；结合状态查询与重复确认进入 `Ended` |
| 粉丝团 | 可收 `Fansclub` 原始事件；完整 User 归一化有限 | 仅消息级 `content`，User 无粉丝团 | User 画像提取等级/团名/sec_uid；全零转 `None` | proto 有 `User.FansClub`，但 User 模型未映射 | 同时支持消息级与用户画像；默认值/缺失语义显式化 |
| 礼物连击 | 暴露原始 Gift 消息，未见统一聚合 | 直接读取计数 | 落库 combo_count，无统一结算状态机 | 按 `groupId/repeatEnd` 聚合，10s 超时与断线 flush | 可借鉴聚合思路，但必须验证字段与幂等 |
| 未知消息 | 原始 `LiveMessage` 可订阅 | 打印 method 后丢弃 | 计数并限量转储原始 payload | `onUnknown` 兜底 | 保留 `Unknown` 事件与限额采样，不中断连接 |
| 测试资产 | 41 个 Go 测试文件 | 0，测试脚本指向缺失文件 | 16 个 pytest 文件 | 0 | 四仓均不能替代本项目的协议帧与故障注入测试 |

## 7. 可借鉴设计与禁止直接复制项

### 7.1 可吸收的设计思路

| 来源 | 可借鉴点 | 转化方式 |
|---|---|---|
| Go | `websocketSigner` 接口、会话画像准备、实现名诊断 | 在 Rust 定义纯协议无关的 `SignProvider`，把 HTTP Provider 作为首个可用实现 |
| Go | `im/fetch` 动态握手与 Web/PC 协议画像 | 作为可插拔 Handshake Strategy；默认策略和参数均需配置与回归样本 |
| Go | `PushFrame` 头优先 ACK、握手心跳协商、gzip 上限、指数退避、离线双确认 | 独立实现状态机与错误类型，不复制 Go 源码 |
| Go | 结构化直播状态码，区分 `unknown/not_found/account_no_room` | 直接进入 Rust 公共 `LiveStatus` 设计 |
| Toolkit | 未加入粉丝团全零默认值 → `None`；`RoomUserSeq` 双计数；未知消息限量 dump | 形成事件归一化规则与脱敏诊断能力 |
| Toolkit | 作者对 `web/enter.status 2/3` 的观察记录 | 只登记为待验证假设，不写成既定协议事实 |
| Java | 外部 HTTP 签名 Provider、`wssUrl + headers + heartbeat + expires` 契约 | 扩展为版本化、可校验、密钥脱敏的 Rust Provider trait |
| Java | 礼物 `groupId/repeatEnd` 聚合、超时与断线 flush | 先做幂等/乱序/缺失字段测试，再决定是否默认开启 |

### 7.2 禁止直接复制或默认启用项

- `douyinLive/jsScript/webmssdk.js`、`dy-comment-cast/lib/sign.js`、Toolkit vendor `sign.js` / `a_bogus.js` 及任何平台混淆脚本。
- `douyinLive/internal/webcastsign/native.go`、`sign/ab_sign.go` 等基于逆向/插桩差分得到的签名实现。
- Toolkit 中受 AGPL-3.0 约束且包含上游第三方脚本的代码或 proto 文件。
- 来源和权属未说明的完整 `douyin.proto` 文件；应仅依据公开协议事实重建最小、可版本化的 Rust schema，并用自有样本验证。
- Java `.env.example` 中的疑似凭据；任何真实 Key、Cookie、Token 都不得进入仓库、日志或错误信息。

## 8. 对 Rust SDK 的直接设计输入

### 8.1 签名与凭据

1. `SignProvider` 至少输出：带版本签名的 `SignedConnection`、WSS URL、请求头、心跳提示、过期时间、Provider 名称/实现名；输入必须显式携带 `web_rid`/`room_id`、UA、Cookie 引用与关联 ID。
2. 默认实现优先采用外部 HTTP Provider 或测试替身；SDK 不附带任何混淆 JS、逆向签名算法、Node/Python/V8 运行时。
3. 凭据采用注入式 Secret 类型，`Debug`/日志默认脱敏；HTTP 错误不得回显 Cookie、Token、完整签名 URL 或查询串。
4. Provider 调用设置连接/请求/总预算超时，区分不可重试配置错误、鉴权错误、限流、临时网络错误和响应校验失败。

### 8.2 房间与直播状态

1. 把 `RoomResolver`、`CredentialStore`、`SignProvider`、`LiveStatusProbe` 分离；`web_rid`、`room_id`、push user ID 使用不同类型或字段。
2. 状态至少包含 `Unknown`、`Live`、`Offline`、`NoRoom`、`NotFound`、`Ended`；空响应、风控页和超时映射为 `Unknown`。
3. 不得用观看人数 `0` 判定离线；`ControlMessage` 的结束事件应结合状态查询与重复确认，防止单条异常控制消息误停会话。
4. 会话 Cookie、`ttwid`、UA、设备 ID 支持缓存、过期清理和重连刷新，并明确区分匿名与授权登录态能力。

### 8.3 协议与连接状态机

1. `PushFrame` 解析先校验帧大小，再按明确编码分支解压；对压缩前后大小、嵌套深度、未知 payload type 和损坏帧分别建模错误。
2. ACK 默认按 `need_ack` 门控，并优先回显原帧 `im-internal_ext`、回退 `Response.internal_ext`；保留“仅 header 存在”测试用例以验证 Go 发现。
3. 心跳支持配置：默认应用层 binary `PushFrame(hb)`，读取握手/响应建议间隔并设置安全下限；另监测 WS Ping/Pong 与业务静默。未经实机样本不得默认采用 Toolkit 的 WS PING 载荷方式。
4. 重连采用有上限的指数退避与 jitter；不可恢复 close code、鉴权失败和明确下播不应无限重试；每次重连重新生成时间上下文并调用 Provider。
5. 显式建模 `Connecting / Connected / Reconnecting / Degraded / Ended / Stopped`，分别暴露连接活跃度、最后业务消息时间、最后心跳时间、重连原因和 Provider 错误。

### 8.4 事件、去重与背压

1. 标准化 `Chat`、`User`、`FansClub`、`LiveStatus` 等事件，同时保留 `UnknownMethod` 与限额原始 payload 供诊断。
2. User 画像同时支持 `fans_club_level`、`fans_club_name`、`sec_uid`、`user_level`；全零或空字符串统一映射为缺失，不伪装为 0 级。
3. 礼物保留 `repeat_count/combo_count/repeat_end/group_id`；若做聚合，需保证超时、断线和重连场景的幂等与恰好一次语义。
4. 去重优先使用稳定服务端消息标识，辅以有界指纹/TTL；有限队列需明确背压策略和丢弃计数，避免无界内存增长。

### 8.5 测试优先级

1. 第一优先级：ACK 双来源与 `NeedAck` 门控、binary 心跳、损坏/超限 gzip、未知 method、重复消息、异常断线、重连退避、上下播切换。
2. 第二优先级：FansClub 全零默认值与未知 type、User 字段缺失、`ControlMessage` 字段名差异、礼物乱序/缺失结算、超大帧。
3. 第三优先级：模拟服务端集成、脱敏真实帧回放、Webhook 兼容、CI 三平台，以及最后才进行的 CPU/RSS/延迟/事件完整性性能对比。

## 9. 阻塞与未验证项

1. **真实连接阻塞**：本次没有自有或明确授权的直播间、账号 Cookie 或可用签名 Provider，因此没有发起真实连接，也没有验证任何签名当前是否有效。
2. **协议样本缺失**：尚未取得脱敏真实 `PushFrame`、`Response`、`ChatMessage`、`FansclubMessage`、`ControlMessage`、`RoomUserSeqMessage` 帧。
3. **ACK 语义未定稿**：Go 声称 `PushFrame` 头与 `Response.internal_ext` 有系统性差异，且当前实现 header 分支未再次检查 `NeedAck`；需抓包样本验证。
4. **心跳方式未定稿**：三仓使用应用层 binary `hb`，Toolkit 使用 WS PING opcode 携带 protobuf 载荷；当前不能判断后者是否为特定版本兼容分支。
5. **状态与控制字段未定稿**：`web/enter.status` 的 `2/3` 语义仅由 Toolkit 作者文档明确说明；`ControlMessage` 字段 2 在 Go 依赖中名为 `action`、其余 schema 中名为 `status`，需原始字节级回归。
6. **字段与登录态未定稿**：匿名是否收不到礼物、FansClub 缺失/默认值路径、不同直播间模式差异，均需授权实机采样。
7. **性能数据缺失**：未运行任何参考实现或 Rust 候选实现，因此本报告不包含 CPU、RSS、延迟或事件完整性数据。
8. **许可证边界未完成法务确认**：混淆 JS、逆向签名实现、外部 proto 与 Java `.env.example` 凭据泄露均需仓库维护者或项目方进一步处置。

## 10. 来源路径索引

### `jwwsjlm/douyinLive`

- 许可证与说明：`references/douyinLive-snapshot/douyinLive-main/LICENSE`、`README.md`
- 房间与状态：`room_info.go`、`live_status.go`、`live_status_api.go`
- 连接与重连：`websocket_connection.go`、`reconnect.go`、`http_context.go`
- 帧与 ACK：`message_decode.go`、`heartbeat.go`、`constants.go`
- 签名：`websocket_signer.go`、`webcast_http_signer.go`、`internal/webcastsign/native.go`、`sign/ab_sign.go`、`jsScript/webmssdk.js`

### `adseng/dy-comment-cast`

- 许可证线索：`package.json`、`docs/声明.md`
- 房间：`src/room.ts`
- 签名：`src/signature.ts`、`lib/sign.js`
- 连接与事件：`src/danmaku.ts`、`src/message-parser.ts`、`proto/douyin.proto`

### `chuanyue98/douyin-live-toolkit`

- 许可证与声明：`LICENSE`、`NOTICE.md`、`pyproject.toml`、`README.md`
- 房间与签名：`src/douyin_live_toolkit/room.py`、`signer.py`
- WebSocket 与分发：`src/douyin_live_toolkit/ws_client.py`、`dispatcher.py`
- vendor：`src/douyin_live_toolkit/vendor/douyinlivewebfetcher/`
- 测试：`tests/`

### `lulajax/DouyinLiveJava`

- 许可证与说明：`LICENSE`、`README.md`、`README.en.md`
- Provider：`client/src/main/java/com/douyinlive/http/SignProvider.java`、`SignClient.java`
- 客户端与协议：`client/src/main/java/com/douyinlive/DouyinLiveClient.java`、`websocket/DouyinWebSocketClient.java`、`util/GzipUtil.java`
- 事件与聚合：`client/src/main/java/com/douyinlive/mapper/MessageRouter.java`、`GiftComboAggregator.java`
- schema：`client/src/main/proto/douyin.proto`
- 安全警示：`.env.example`（疑似凭据，不复述）

## 11. 最终判断

四仓可以形成互补的证据三角：Go 仓库给出最完整的可靠性与状态机设计，Toolkit 给出最丰富的字段归一化与未知消息观测思路，Java 仓库给出最清晰的签名 Provider 外部化与礼物连击聚合契约，TS 仓库则集中暴露了“以人数猜状态、静默吞错、无限固定重连”的反面模式。任何真实协议结论仍应回到授权直播间样本与模拟服务端；本项目应独立实现 Rust 类型、状态机、队列、去重与测试，只吸收设计思想，不复制授权链不清的签名代码、混淆脚本、AGPL 实现或未经核实的 schema。
