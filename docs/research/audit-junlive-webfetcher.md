# JunLive 与 DouyinLiveWebFetcher 源码审计报告

> 审计日期：2026-12-29（UTC）  
> 审计范围：抖音弹幕采集链路、房间解析、认证与签名、WebSocket、Protobuf、gzip、心跳、ACK、重连、粉丝团字段、下播判断及许可证  
> 结论边界：本报告只依据固定提交的公开源码、仓库元数据和 issue 记录；未进行真实直播间连接，也未独立复现 issue 中报告的平台故障。

## 1. 审计结论

1. **JunLive 的 Rust 实现更适合作为结构参考，但不能直接满足本项目运行时约束。** 它使用 Tokio、`tokio-tungstenite`、`flate2` 和手写 Protobuf 解析，具备多 host 尝试与重连循环；但签名依赖内嵌 QuickJS 执行第三方 `sign.js`，且缺少 ACK、消息去重、有限队列、背压、下播事件和完整状态模型。
2. **DouyinLiveWebFetcher 的协议处理更完整，适合作为报文和状态字段的对照实现。** 它明确展示了 `Response.need_ack` 对应的二进制 ACK 格式、ControlMessage 下播状态，以及 FansClub 等字段；但它依赖 Python、Node/MiniRacer、`sign.js` 和 `a_bogus.js`，并且没有可靠重连、去重或异常隔离。
3. **两个仓库都不能提供可直接复用且权属清晰的 WebSocket 签名实现。** JunLive 明确声明 `sign.js` 是字节跳动专有代码且不在 MIT 授权范围内；WebFetcher 整体为 AGPL-3.0，仓库内的多个混淆 JS 与 `ac_signature.py` 还存在第三方权属不清的问题。本项目应只定义可替换的 `SignProvider` 接口，不应把上述脚本复制进 Rust SDK。
4. **状态字段存在必须通过实机验证的语义歧义。** JunLive 把房间对象的 `status == 2` 判定为直播中；WebFetcher 注释称 `room_status: 2` 为已结束、`0` 为直播中，但代码读取的是 `data.room_status` 且只打印布尔值，没有据此驱动状态机。两者字段路径和枚举语义不同，不能据此直接定稿 SDK 的 LiveStatus 映射。
5. **公开 issue 表明协议易变且匿名能力正在收紧。** WebFetcher 有 55 个开放 issue，涉及房间 ID 提取失败、空响应、只收到心跳、礼物推送要求登录 Cookie、连麦断流、重复礼物、粉丝团字段缺失、高流量漏消息和 schema 过期等。这些是用户报告，不是本次审计的实测结论，但应转化为测试门禁和可观测性需求。

## 2. 审计基线与取证方式

### 2.1 固定版本

| 仓库 | 默认分支 | 审计 Commit SHA | 提交时间（UTC） | 审计时维护状态 |
|---|---:|---|---:|---|
| `xinyuzjj/junlive` | `master` | `4ebe16dd5e3c78014d6006dda4b8b89177511852` | 2026-12-29 09:25:44 | 活跃；审计时 14 stars、1 fork、2 个开放 issue |
| `saermart/DouyinLiveWebFetcher` | `main` | `40a904bdb0561a5a9c958a95634a29681cc4fbf4` | 2026-09-08 07:58:58 | 低活跃；审计时 1931 stars、594 forks、55 个开放 issue，未归档 |

### 2.2 网络阻塞与替代取证

- 计划中的 `git clone https://github.com/...` 在本机访问 `github.com:443` 时连续超时，`git ls-remote` 和普通 GitHub 页面访问也失败，因此**没有取得完整 Git clone**。
- `api.github.com` 与 `raw.githubusercontent.com` 可访问。实际审计使用 GitHub API 固定元数据、commit、tree、issue，并按上述 SHA 从 `raw.githubusercontent.com` 下载相关源码文件。
- `codeload.github.com` 的 JunLive zip 下载被截断，解压时报 `Truncated input file`；该半成品目录不能作为完整源码快照。WebFetcher zip 已下载但未成功解压到目标目录。
- 本地证据位于：
  - `<workspace>\references\junlive-files\`
  - `<workspace>\references\webfetcher-files\`
  - `<workspace>\references\junlive-commits.json`
  - `<workspace>\references\junlive-tree.json`
  - `<workspace>\references\junlive-issues.json`
  - `<workspace>\references\webfetcher-repo.json`
  - `<workspace>\references\webfetcher-commits.json`
  - `<workspace>\references\webfetcher-tree.json`
  - `<workspace>\references\webfetcher-issues.json`
- 因而本报告可核对具体固定提交下的文件和行号，但“完整仓库构建/测试”属于当前阻塞项。

## 3. 最近提交与维护时间线

### 3.1 JunLive

| 时间（UTC） | Commit | 事件 |
|---|---|---|
| 2026-12-29 | `4ebe16d` | 最新提交，修复斗鱼回放弹幕分页覆盖范围 |
| 2026-12-29 | `1e70554` | 发布 v1.3.9，新增 PandaLive、Windows 便携版 |
| 2026-12-18 | `3769cf0` | 锁定 Tauri 与插件版本 |
| 2026-12-15 | `3276234` | v1.3.7，包含抖音人数、B 站弹幕修复等 |
| 2026-12-06 | `a8cde65` | 修复抖音缺 `ttwid` 导致空响应 |
| 2026-10-20 | `856228d` | v1.3.4 相关发布维护 |

判断：JunLive 近期仍在高频维护，且 2026-12-06 专门修复了抖音 `ttwid` 空响应问题；但当前 issue 列表中没有针对其抖音弹幕链路的明确故障记录，不能据此推断实机兼容性。

### 3.2 DouyinLiveWebFetcher

| 时间（UTC） | Commit | 事件 |
|---|---|---|
| 2026-09-08 | `40a904b` | 更新 README，为当前 HEAD |
| 2026-08-26 | `20a64a0`、`81df2dc`、`22e0222` | 更新 README、编译 dylive v1.0.0 |
| 2025-09-27 | `360cd37` | 记录弹幕接口测试成功 |
| 2025-09-13 | `c7be5dd` | 增加 `a_bogus`、`_ac_signature` |
| 2025-09-10 | `77a6980` | 记录弹幕接口测试成功 |

判断：代码层最近一次明显协议调整集中在 2025-09；2026 年提交主要是文档和编译版发布。README 记录了截至 2026-08-26 的作者测试声明，但本次没有条件复验。开放 issue #167 中维护者明确表示维护困难。

## 4. 许可证与来源矩阵

| 对象 | 仓库声明 | 实际约束 | 本项目可采取的方式 |
|---|---|---|---|
| JunLive 作者编写的 Rust/Vue/文档 | MIT | `LICENSE` 声明 MIT；但 GitHub API 将仓库识别为 `Other/NOASSERTION`，因为 LICENSE 附有第三方排除说明 | 可作为阅读与独立实现参考；若直接复用实质代码，保留版权与许可声明并逐文件核验来源 |
| `src-tauri/src/danmaku/sign.js` | 第三方专有代码 | LICENSE 明确称其为抖音网页端 `window.byted_acrawler` 混淆脚本（标注版本 `1.0.0.53`），版权归字节跳动，**不在 MIT 授权范围** | 禁止复制、内嵌或随 SDK 分发 |
| JunLive `douyin_a_bogus.rs` | 位于 MIT 仓库 | LICENSE 的第三方排除章节只点名 `sign.js`，但该文件实现了签名算法，算法来源与独立创作边界仍需单独确认 | 不直接移植；如未来采用，先完成来源与授权审查 |
| DouyinLiveWebFetcher 整体 | AGPL-3.0 | README 另声明仅供学习研究、禁止商业谋利等；仓库整体受 AGPL-3.0 约束 | 不复制实现进入本项目，除非项目接受 AGPL 兼容策略；仅提炼协议事实并自行实现 |
| WebFetcher `sign.js`、`sign_v0.js`、`webmssdk.js`、`a_bogus.js` | 位于 AGPL 仓库 | 多个大文件为混淆 JS，注释/来源无法证明由仓库作者独立创作；可能包含字节跳动或其他第三方专有代码 | 禁止复制；只记录其接口行为作为黑盒协议证据 |
| WebFetcher `ac_signature.py` | 位于 AGPL 仓库 | 计算 `__ac_signature`，来源及再分发权属未单独说明 | 不直接复制，需另行确认来源 |
| WebFetcher `protobuf/douyin.proto` | 位于 AGPL 仓库 | 注释显示参考了多个外部项目，字段来源分散 | 不整文件照搬；仅根据公开协议事实重新设计最小 schema 与测试样本 |

说明：以上是工程合规判断，不构成法律意见。任何直接代码复用都应在实现前单独确认。

## 5. JunLive 源码审计

### 5.1 总体链路

证据文件：

- `references/junlive-files/src-tauri/src/danmaku/mod.rs`
- `references/junlive-files/src-tauri/src/danmaku/douyin.rs`
- `references/junlive-files/src-tauri/src/danmaku/sign.rs`
- `references/junlive-files/src-tauri/src/platforms/douyin.rs`
- `references/junlive-files/src-tauri/src/platforms/douyin_a_bogus.rs`
- `references/junlive-files/src-tauri/Cargo.toml`

流程为：获取 `ttwid` → 调用 `/webcast/room/web/enter/` 解析 `room_id` 和主播 UID → 构造 WebSocket 查询串 → QuickJS 执行 `sign.js` 生成 `signature` → 依次尝试五个 WS host → 每 5 秒发送心跳 → 解压并解析 ChatMessage → 断线 3 秒后重建连接。

### 5.2 房间解析与 `ttwid`

- `platforms/douyin.rs:222-263` 展示了 `ttwid` 获取逻辑：先读取进程内缓存，未命中时向 `https://ttwid.bytedance.com/ttwid/union/register/` 发送固定 JSON，解析 `Set-Cookie` 中的 `ttwid`。
- `platforms/douyin.rs:265-296` 中，接口返回空 body 时会换显式 `Cookie: ttwid=...` 重试一次；仍为空则清理缓存。
- `platforms/douyin.rs:417-467` 的 `room_detail`：
  - 可选预热直播间页面 3 秒；
  - 调用 `/webcast/room/web/enter/`，从 `data.data[0]` 读取房间；
  - 从 `data.user` 读取主播昵称、头像；
  - 以 `r0.status == 2` 判定直播中。
- `danmaku/douyin.rs:210-259` 又独立实现了一次进入房间逻辑，从 `data.data[0].id_str` 取内部 `room_id`，从 `data.user.id_str` 取 UID；拿不到 UID 时使用硬编码值 `<fallback-id>`。

风险：

- 房间查询和弹幕连接各自构造请求，参数与字段路径没有共享模型，容易发生版本漂移。
- UID 回退为硬编码常量可能掩盖解析失败，并污染签名参数和连接标识。
- 只凭 `status == 2` 判定直播中，缺少对未开播、已结束、封禁、回放和字段缺失的区分。

### 5.3 签名实现

- `danmaku/sign.rs:16-78` 定义 13 个固定顺序字段：
  `live_id=1, aid=6383, version_code=180800, webcast_sdk_version=1.0.14-beta.0, room_id, sub_room_id, sub_channel_id, did_rule=3, user_unique_id, device_platform=web, device_type, ac, identity=audience`。
- 参数以逗号连接后取 MD5 十六进制，再在 QuickJS 中加载 `sign.js` 并调用 `get_sign(md5)`。
- `danmaku/douyin.rs:288-300` 将该结果作为 `signature` 放入 WebSocket URL。
- `Cargo.toml` 使用 `rquickjs 0.9`，`sign.js` 通过 `include_str!` 嵌入二进制。

风险与约束：

- 运行时包含 JS 引擎并执行专有签名脚本，不满足“不得强制依赖外部 JS 解释器”的产品方向，也不具备清晰分发权。
- 签名逻辑强绑定当前字段顺序和常量；服务端更新后只能通过替换 `sign.js` 修复。
- 注释称单次签名约 30ms，但本报告没有复测该数据。
- `platforms/douyin_a_bogus.rs:442-455` 提供原生 Rust `a_bogus`，但弹幕源码注释称服务端对 WS 不认 `a_bogus`；该说法是仓库作者经验，需由授权实机验证。

### 5.4 WebSocket 与查询参数

- `danmaku/douyin.rs:23-29` 固定五个 host：
  `webcast3-ws-web-lq`、`webcast5-ws-web-lf`、`webcast5-ws-web-hl`、`webcast3-ws-web-hl`、`webcast3-ws-web-lf`。
- `danmaku/douyin.rs:268-286` 动态生成 `cursor` 与 `internal_ext`，其中包含 `room_id`、`did`、时间戳、`seq:1` 和固定 `wrds_v`。
- 连接请求携带 `Origin`、房间 `Referer`、UA、`Accept`、`Accept-Language` 和 `Cookie: ttwid=...`。
- 每个 host 连接超时 12 秒；全部失败后等待 10 秒重新签名并重试。
- 断线后固定等待 3 秒，没有指数退避、抖动、连接稳定性指标或熔断。

### 5.5 帧格式、gzip 与 Protobuf

- `danmaku/douyin.rs:31-99` 为手写最小 Protobuf reader，支持 wire type 0、1、2、5，遇到 group 等类型返回失败。
- `dy_unwrap`（`:175-193`）读取 PushFrame 的 `payloadType=7` 与 `payload=8`；若完全没有可识别字段，则把整个输入当作 payload。
- `gunzip`（`:110-118`）检查 gzip magic `1f 8b` 后解压；失败时上层退回未解压 payload。
- `dy_parse_chat`（`:124-173`）仅处理 Response field 1 中的消息，当 method 包含 `ChatMessage` 时解析 ChatMessage 的 user 与 content。
- 该实现不会保留未知字段，也没有 gzip 解压大小上限、嵌套深度上限或单帧大小上限，面对恶意/异常帧存在资源风险。
- 由于解析失败被静默跳过，无法区分“空帧”“未知 method”“schema 漂移”“压缩错误”。

### 5.6 心跳、ACK、事件与可靠性

- `dy_heartbeat()`（`:101-108`）构造 `PushFrame{payload_type:"hb"}`。
- `danmaku/douyin.rs:354-376` 建连后立即发送一次 WebSocket `Ping`，之后每 5 秒发送一次；收到 WebSocket `Ping` 时回 `Pong`。
- **没有实现 Response ACK。** 代码完全不读取 `Response.needAck`、`internalExt` 或 `PushFrame.logId`。
- 只处理 Binary 帧，Text 帧被忽略；没有应用层心跳应答确认、空闲超时或半开连接探测。
- 事件层仅输出聊天：
  `DanmakuMsg { platform, user, text, color, kind, ts }`。
- 未标准化输出 User、FansClub、LiveStatus、进入、礼物、点赞、统计等事件。
- 没有消息去重、有限队列、背压、丢弃计数、断线补状态或下播判定。

## 6. DouyinLiveWebFetcher 源码审计

### 6.1 总体链路

证据文件：

- `references/webfetcher-files/liveMan.py`
- `references/webfetcher-files/ac_signature.py`
- `references/webfetcher-files/protobuf/douyin.proto`
- `references/webfetcher-files/douyin.proto`
- `references/webfetcher-files/README.MD`
- `references/webfetcher-files/requirements.txt`

流程为：访问首页获取 `ttwid` → 请求直播间 HTML 并用正则提取内部 `roomId` → 计算签名后调用房间接口获取状态 → 构造单 host WebSocket URL → 用 `sign.js` 计算 `signature` → 线程每 5 秒发心跳 → 解压 Response → 必要时回 ACK → 按 method 分发消息。

### 6.2 房间解析与状态

- `liveMan.py:133-151`：访问 `https://live.douyin.com/` 并取 `ttwid` Cookie。
- `liveMan.py:153-178`：请求 `https://live.douyin.com/{live_id}`，使用正则 `roomId\\":\\"(\d+)\\"` 提取内部房间 ID。
- 该正则在无匹配时打印错误，但仍尝试执行 `match.group(1)`，会触发 `AttributeError`；issue #154、#166 报告了同一现象。
- `liveMan.py:180-202`：通过 `www.douyin.com` Cookie 获取 `__ac_nonce`，调用 Python `ac_signature.py` 生成 `__ac_signature`，并通过 ExecJS 执行 `a_bogus.js` 生成 `a_bogus`。
- `liveMan.py:204-236`：调用 `/webcast/room/web/enter/`，同时传 `web_rid`、`room_id_str`、`msToken`、`a_bogus` 及多种 Cookie。
- 源码注释称 `room_status: 2` 表示已结束、`0` 表示直播中，但代码只执行 `['正在直播', '已结束'][bool(room_status)]`，没有用该状态驱动连接生命周期。

风险：

- HTML 正则解析高度脆弱，属于已有多发故障点。
- `a_bogus` 计算在注释中被说明“成功率不是 100%”，且 issue #152 报告中文参数问题。
- `room_status` 字段路径和枚举值与 JunLive 的 `room.status == 2` 不同，必须先取得真实响应样本再定义统一模型。

### 6.3 签名实现

- `liveMan.py:58-90` 从 URL query 中取 13 个字段，顺序与 JunLive 一致，拼接逗号后取 MD5。
- 通过 `py_mini_racer.MiniRacer` 加载 `sign.js` 并调用 `get_sign(md5_param)`。
- 注释保留 `sign_v0.js` + `getSign` 的旧方案，但当前默认仍为 `sign.js`。
- `requirements.txt` 固定 `PyExecJS`、`mini_racer`、`websocket-client` 等版本；README 要求 Python 3.7+、NodeJS 18.2.0 和 protoc。

结论：与 JunLive 相同，签名算法本体不可作为本项目可复用资产；该实现也明显不满足“无 Python/Node/JS 运行时”的约束。

### 6.4 WebSocket 与心跳

- `liveMan.py:238-275` 使用单 host：
  `webcast100-ws-web-lq.douyin.com`，路径 `/webcast/im/push/v2/`。
- 查询串使用固定的 `internal_ext` 时间戳与硬编码 `user_unique_id=<internal-id>`，未使用从房间响应取到的真实 UID。
- WebSocket 请求头只带 `Cookie: ttwid=...` 与 UA。
- `run_forever()` 外层只捕获异常并 `stop()`/重新抛出，没有自动重连循环。
- `liveMan.py:277-290` 启动线程，每 5 秒发送 `PushFrame(payload_type='hb')` 的 WebSocket PING 帧。

### 6.5 帧解压、ACK 与消息分发

- `liveMan.py:299-338`：
  - 把收到的消息直接按 `PushFrame` 解析；
  - 固定对 `package.payload` 执行 `gzip.decompress`；
  - 解析为 `Response`；
  - 当 `response.need_ack` 为真时构造 ACK；
  - 遍历 `response.messages_list` 并分发。
- **ACK 格式（`liveMan.py:311-316`）**：
  - `PushFrame.log_id = package.log_id`
  - `PushFrame.payload_type = "ack"`
  - `PushFrame.payload = response.internal_ext.encode("utf-8")`
  - 以 WebSocket Binary 帧发送。
- 已登记方法包括 Chat、Gift、Like、Member、Social、RoomUserSeq、Fansclub、Control、EmojiChat、RoomStats、RoomMessage、RoomRank、RoomStreamAdaptation。
- `liveMan.py:321-338` 使用 `dict.get(method)(payload)` 后直接调用；未知 method 会先产生 `TypeError`，随后被宽泛的 `except Exception: pass` 吞掉。解析错误和未知消息都无法观测。
- `liveMan.py:423-429` 中 `ControlMessage.status == 3` 会打印“直播间已结束”并调用 `self.stop()`；这是仓库内明确的下播消息判断。
- 没有消息去重、有界队列、背压、统计指标或高流量丢弃策略。

### 6.6 Protobuf schema 审计

本地 `protobuf/douyin.proto` 与根目录 `douyin.proto` 均存在，但根目录文件约 285KB，包含重复或冲突的 message 名称，例如 `User` 出现多次；较小文件与根目录文件的字段编号也可能随来源不同而变化。SDK 不应整文件照搬。

当前仓库使用到的核心字段：

| Message | 关键字段 |
|---|---|
| `PushFrame` | `1 seqId`、`2 logId`、`3 service`、`4 method`、`5 headersList`、`6 payloadEncoding`、`7 payloadType`、`8 payload` |
| `Response` | `1 messagesList`、`2 cursor`、`3 fetchInterval`、`4 now`、`5 internalExt`、`6 fetchType`、`7 routeParams`、`8 heartbeatDuration`、`9 needAck`、`10 pushServer`、`11 liveCursor`、`12 historyNoMore` |
| `Message` | `1 method`、`2 payload`、`3 msgId`、`4 msgType`、`5 offset`、`6 needWrdsStore`、`7 wrdsVersion`、`8 wrdsSubKey` |
| `Common` | `1 method`、`2 msgId`、`3 roomId`、`4 createTime`、`15 user` |
| `ChatMessage` | `1 common`、`2 user`、`3 content`、`15 eventTime`、`22 rtfContent` |
| `User` | `1 id`、`2 shortId`、`3 nickName`、`4 gender`、`24 fansClub`、`46 secUid`、`1028 idStr` |
| `FansClub` | `1 data`、`2 preferData` |
| `FansClubData` | `1 clubName`、`2 level`、`3 userFansClubStatus`、`4 badge`、`5 availableGiftIds`、`6 anchorId` |
| `UserBadge` | `1 icons`、`2 title` |
| `FansclubMessage` | `1 commonInfo`、`2 type`、`3 content`、`4 user` |
| `ControlMessage` | `1 common`、`2 status` |
| `RoomUserSeqMessage` | `1 common`、`2 ranksList`、`3 total`、`4 popStr`、`6 popularity`、`7 totalUser`、`8 totalUserStr` |

粉丝团语义存在两处不稳定证据：

- `protobuf/douyin.proto:703-709` 注释称 `FansclubMessage.type`：升级为 1、加入为 2。
- issue #105 报告实际出现 `type=6`；issue #159 报告粉丝团升级消息缺失或内容为空。

因此 SDK 应保留原始 `type`，以“已知值映射 + Unknown/Other”处理，不能在缺少真实样本时把 1/2 当作完整枚举。

## 7. 协议差异矩阵

| 能力 | JunLive | DouyinLiveWebFetcher | 对本项目的含义 |
|---|---|---|---|
| 房间入口解析 | JSON `/webcast/room/web/enter/`，读取 `data.data[0].id_str`、`data.user.id_str` | 先抓 HTML 正则提取 `roomId`，再用房间接口查询状态 | 优先采用结构化 JSON；HTML 正则只作诊断或备用 |
| `ttwid` | 首页 Cookie；另有注册接口兜底 | 首页 Cookie | 会话层应缓存、失效清理、可重试 |
| 房间状态 | `room.status == 2` 视为直播中 | 注释称 `room_status` 0/2，但代码未用于控制；另有 `ControlMessage.status == 3` 下播 | 必须实机采样两种响应，明确 `unknown/live/offline/ended` |
| 房间查询附加认证 | `ttwid`；房间列表使用原生 Rust `a_bogus` | `ttwid`、`msToken`、`__ac_nonce`、`__ac_signature`、`a_bogus` | 将房间解析和 WS 签名拆成不同 Provider/策略，不硬编码单一方案 |
| WS 签名 | 13 字段 MD5 后由 QuickJS 执行 `sign.js` | 同一字段顺序，由 MiniRacer 执行 `sign.js` | 抽象 `SignProvider`；SDK 不捆绑脚本 |
| WS host | 五个候选，逐个尝试 | 单 host | SDK 应可配置 host 池并记录失败原因 |
| WS 查询参数 | 动态时间戳和 `room_id`/`uid`，真实 UID | 查询串多处硬编码旧时间与 UID | 每次重连都应重新生成上下文并签名 |
| 心跳 | PushFrame `hb`，作为 WS Ping，每 5 秒 | 相同 | 需同时支持 WS Ping/Pong 与应用层活跃度观测 |
| ACK | 未实现 | `needAck` 时发 binary PushFrame，回传 `log_id` 与 `internal_ext` | Rust 内核必须实现并测试 |
| gzip 容错 | gzip 失败退回原始 payload | 直接 `gzip.decompress`，异常向上冒泡 | 严格校验压缩帧并限制解压尺寸 |
| Protobuf | 手写最小 parser，只取 Chat | generated schema，覆盖更多事件，但吞异常 | 采用 typed Prost/自定义可容错 schema，记录未知 method 与解析错误 |
| 断线重连 | 固定 3 秒，重建 URL 与签名 | 无重连循环 | 采用有上限的指数退避+抖动+状态事件 |
| 事件标准化 | 仅 Chat | 多种 method，但直接打印/无统一模型 | 建立 Chat/User/FansClub/LiveStatus 等稳定事件 |
| 去重/背压 | 无 | 无 | SDK 必做 bounded queue、去重窗口与丢弃指标 |
| 下播判断 | 未在 WS 循环中处理 | `WebcastControlMessage.status == 3` 关闭连接 | 需要 ControlMessage 与房间状态轮询双重验证 |
| 运行时 | Rust + Tokio + QuickJS | Python + Node/MiniRacer | 两者均不能直接成为最终运行时 |

## 8. 公开 issue 中的已知故障证据

以下均来自 `references/webfetcher-issues.json` 和 `references/junlive-issues.json`，仅代表仓库用户报告。

| 仓库/Issue | 报告内容 | 对应设计需求 |
|---|---|---|
| WebFetcher #109 | 礼物消息收到两次 | 基于 `msgId`/`logId`/事件指纹的重复抑制与重复测试 |
| #111、#140、#142 | 挂一段时间后无消息、只发心跳、疑似风控 | 空闲超时、心跳观测、可区分“连接活着但无业务流” |
| #143 | 用户担心 5 秒心跳频率 | 心跳间隔应可配置；以协议响应和平台规则为准 |
| #155 | 连麦时弹幕断开 | 异常断线模拟、快速重连与事件连续性指标 |
| #170 | 大流量下漏消息 | 有限队列、背压策略、丢弃计数与完整性基准 |
| #117 | 进入消息 `sec_uid` 为空 | User 字段区分 `secUid` 与 `idStr`，允许字段缺失 |
| #105、#107、#159 | FansClub `type=6`、等级缺失、升级消息缺失/空白 | 保留原始字段、版本化枚举、独立 FansClub 事件与未知值回归样本 |
| #146 | `douyin.proto` 很大且旧字段过期 | 最小稳定 schema、未知字段容忍、版本化回归样本 |
| #152 | `a_bogus.js` 对中文参数异常 | 若未来实现房间查询签名，必须覆盖 Unicode 输入测试 |
| #154、#166 | HTML 找不到 `roomId` | 避免依赖页面正则；提供结构化解析与明确错误码 |
| #156 | Brotli 解码失败 | HTTP 客户端压缩协商要明确，错误不可被静默吞掉 |
| #158 | 语音直播间无法收到 GiftMessage | 能力差异要显式建模，不能把缺失误判为采集故障 |
| #160、#161、#162、#164 | 收不到礼物；报告称登录 Cookie 才可接收 | 凭据策略与匿名/登录能力分级；不得伪造登录态 |
| #122、#123、#129、#130 | 历史协议变化、空响应、只收到心跳 | 签名/解析适配层、版本检测、错误遥测与回归样本 |
| #167 | 维护者表示难以持续维护 | 不能把单一参考实现视为长期协议权威 |
| JunLive #3、#4 | 播放异常及建议、PandaLive 需求 | 当前 issue 中未发现可归因于抖音弹幕的开放故障，但样本量很小 |

## 9. 对 Rust SDK 的直接设计输入

1. **签名边界**
   - 定义纯同步/异步可替换的 `SignProvider`，输入为明确版本化的参数结构，输出为签名及诊断信息。
   - SDK 默认不附带任何混淆 JS、专有签名脚本或 JS 引擎。
   - 签名失败必须映射为独立错误，不得无限重试掩盖授权或适配器缺失。

2. **房间与会话**
   - 将 `RoomResolver`、`CredentialStore`、`SignProvider` 分离。
   - `ttwid`、Cookie、UA、设备标识均属于会话状态，支持注入、缓存、过期与安全序列化。
   - 房间状态模型至少包含 `Unknown`、`Live`、`Offline`、`Ended`；字段缺失不能默认 `Offline`。

3. **协议层**
   - 帧解析要区分 gzip 压缩、非压缩、损坏压缩、超限、未知 payloadType。
   - Protobuf 保留未知字段，并对 gzip 解压、嵌套深度、单帧大小设置上限。
   - ACK 必须使用原帧 `logId` 与 Response `internalExt` 生成 binary PushFrame。
   - 所有 method 都应有未知事件落点与计数，不允许宽泛吞异常。

4. **连接状态机**
   - 显式建模 Connecting、Connected、Reconnecting、Degraded、Stopped。
   - 心跳与业务静默分别监测；重连使用有上限的指数退避与抖动。
   - 每次重连重新生成时间相关 query/internal_ext 并调用 `SignProvider`。

5. **事件与背压**
   - 标准化 Chat、User、FansClub、LiveStatus；原始 method/payload 摘要可作为诊断事件。
   - 使用有界队列；明确背压策略（等待、丢弃最旧、断开重连或计数丢弃），并暴露指标。
   - 去重键优先使用稳定的服务端消息标识，辅以事件指纹，并设定有界 TTL。

6. **测试优先级**
   - 第一优先级：ACK、心跳、gzip 错误、未知 method、重复消息、断线重连、上下播切换。
   - 第二优先级：FansClub 未知 type、User 字段缺失、schema 未知字段、超大解压载荷。
   - 第三优先级：性能、CPU/RSS、端到端延迟和事件完整性。

## 10. 阻塞与未验证项

1. **完整 clone 阻塞**：GitHub Git/HTTPS 入口在当前环境超时；已改用固定 SHA 的 GitHub API 与 raw 文件完成定向源码审计，但没有完整仓库，因此未运行两个参考仓库的构建和测试。
2. **真实连接阻塞**：本次没有提供自有或明确授权的测试直播间、账号 Cookie 或签名 Provider，因此未发起真实连接。
3. **签名有效性未验证**：没有复验 `sign.js` 当前是否仍被平台接受，也没有验证 `a_bogus` 与 X-Bogus 的当前服务端行为。
4. **协议样本缺失**：尚未取得脱敏真实 PushFrame/Response/ChatMessage/FansclubMessage/ControlMessage 帧，字段映射只能依据公开源码与 issue。
5. **状态枚举未定稿**：`room.status == 2` 与 `room_status` 的语义、`ControlMessage.status == 3` 的上下播迁移仍需真实样本确认。
6. **性能数据缺失**：没有运行 JunLive、DyHub 或本 SDK 的连接/资源对比，本报告不包含任何实测性能结论。
7. **许可证边界未完成法务确认**：本报告给出工程风险分级，但 `a_bogus.rs`、WebFetcher 各 JS 与 proto 的原始来源仍需人工权属核验。

## 11. 来源路径索引

### JunLive

- 许可证：`references/junlive-files/LICENSE`
- 依赖：`references/junlive-files/src-tauri/Cargo.toml`
- 弹幕入口：`references/junlive-files/src-tauri/src/danmaku/mod.rs`
- 抖音弹幕：`references/junlive-files/src-tauri/src/danmaku/douyin.rs`
- 签名桥：`references/junlive-files/src-tauri/src/danmaku/sign.rs`
- 房间解析：`references/junlive-files/src-tauri/src/platforms/douyin.rs`
- `a_bogus`：`references/junlive-files/src-tauri/src/platforms/douyin_a_bogus.rs`
- 提交与 issue 元数据：`references/junlive-commits.json`、`references/junlive-issues.json`

### DouyinLiveWebFetcher

- 许可证与说明：`references/webfetcher-files/LICENSE`、`references/webfetcher-files/README.MD`
- 主采集器：`references/webfetcher-files/liveMan.py`
- `__ac_signature`：`references/webfetcher-files/ac_signature.py`
- 协议定义：`references/webfetcher-files/protobuf/douyin.proto`、`references/webfetcher-files/douyin.proto`
- 仓库与 issue 元数据：`references/webfetcher-repo.json`、`references/webfetcher-issues.json`

## 12. 最终判断

JunLive 提供了较现代的 Rust 连接骨架，WebFetcher 提供了更完整的协议字段和 ACK 细节，但二者都不能作为可直接嵌入的最终实现。最稳妥路线是：只吸收公开协议事实，在独立 Rust Workspace 中重新实现类型、状态机、去重与背压；通过 `SignProvider` 隔离签名授权与协议变更；以脱敏真实帧和模拟 WebSocket 服务端验证 ACK、心跳、异常断线与上下播状态，再决定任何真实连接测试与性能对比。
