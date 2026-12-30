# 真实环境验证

> 日期：2026-12-29  
> 状态：**已通过一次授权房间的短时真实直连；长期稳定性、完整事件与性能对比仍未验证**

2026-12-29 随后进行了不设置 `ttwid` 的直连窗口。SDK 从 `live.douyin.com` 读取服务器 Cookie 后完成原生签名 WebSocket 握手。此前约 81 秒窗口收到 152 帧、270 条消息、10 条 Chat、186 条成员、10 条 JSON 横幅、20 条房间统计、20 条 RoomUserSeq、1 条小时榜入口、3 条房间榜、1 条点赞和 4 条社交事件，发送 144 次 ACK、8 次 binary 心跳，0 次重连、0 条畸形消息。最新 release 短测约 31 秒收到 63 帧、134 条消息、9 条 Chat、87 条成员、7 条横幅、8 条房间统计、9 条带贡献者列表的 RoomUserSeq、1 条房间同步、1 条小时榜入口、1 条房间榜、2 条常驻访客、1 条低活跃引导和 1 条低活跃引导聊天，发送 60 次 ACK、3 次 binary 心跳，0 条协议错误。礼物和评论话题在这两个窗口均未出现，不能把它们写成真实平台已收到。该结果只证明当前授权房间和当时协议窗口，不能替代长时间稳定性或其他房间验证。

## 1. 当前结论

本次房间动态窗口使用 `web_rid=<web-room-id>` 做授权测试。全部网络请求显式关闭代理并直连：

| 项目 | 实测结果 |
|---|---|
| 房间解析 | 成功；内部 `room_id=<internal-id>`，`room.status=2`，`owner_uid` 与非空标题均返回 |
| WebSocket 握手 | 原生 Rust 签名在显式短期 `ttwid` 路径通过；随后不设置 `ttwid` 的自动获取 smoke 也通过；此前外部签名路径也通过 |
| 短时会话 | 外部签名对照：33 帧、26 条消息、5 条聊天；Rust 原生签名窗口约 566 秒：193 帧、112 条消息、37 条聊天、57 条未标准化消息、0 条消息解码失败。按当前版本的参考清单，其中已知 method 输出 `known_opaque`，清单外才输出 `unknown` |
| 心跳 | 应用层 binary `PushFrame(hb)` 已验证；原生窗口 `heartbeatsSent=56` |
| ACK | `needAck` 路径已验证；原生窗口 `acksSent=137` |
| 重连 | 原生窗口未发生重连（`reconnects=0`）；收到 `ControlMessage.status=3` 后按下播结束 |
| 观众数据 | 已授权访问公开直播内容，但逐条事件、昵称、头像、用户 ID、`sec_uid` 等均未写入文件或提交 |

第一次未签名的探测握手返回 `HTTP 200` 而失败。此前使用本机固定版本 DyHub 检出的现有 `third_party/douyin-sign/sign.js` 临时生成查询签名，并完成一次约 41 秒的真实连接。随后使用本 SDK 的独立 Rust 原生签名器，配合短期 `ttwid` 和与查询一致的 `user_unique_id`，先完成 1.4 秒握手短测，再持续约 566 秒，收到 193 帧、112 条消息、37 条聊天，发送 137 次 ACK 和 56 次 binary 心跳，期间 0 次重连、0 条畸形消息，最终收到 `ControlMessage.status=3` 并正确结束。该外部脚本仅作为对照测试源被执行，没有复制进 SDK 源码、资源或构建产物，也没有随本仓库分发。**SDK 采集进程本身不依赖 Node.js、Python、Chromium 或 JS 解释器。**这些结果只证明当前房间和当前凭据窗口可用，不声明长期兼容性，也不把临时签名或 Cookie 纳入仓库。

## 2. 本次实测边界

| 项目 | 实测证据 | 尚未验证 |
|---|---|---|
| 房间查询接口当前字段 | `room.status=2` 返回 `live`，内部 `room_id` 可用于签名和握手 | 下播/未知状态反复切换 |
| WSS endpoint/query 与签名参数 | 真实握手成功并收到直播帧 | 不同地区、账号和签名服务 |
| Rust 原生 WebSocket 签名 | `--native-signature` 直连握手成功；固定向量与约 566 秒真实窗口均通过 | 算法更新、不同账号与长时间重连 |
| 应用层 binary 心跳 | 原生窗口约 566 秒发送 56 次，连接继续接收帧 | 更长时间稳定性、网络抖动和 `heartbeat_duration` 动态覆盖 |
| ACK 的 `internalExt`/header 差异 | 原生窗口发送 137 次 ACK；发送后连接持续接收帧 | 平台是否逐条处理、不同 `needAck` 变体 |
| 粉丝团字段/灯牌等级 | 在标准化输出中观察到 `fansClub`/用户字段 | 系统化逐字段对照和多房间验证 |
| `ControlMessage.status=3` 下播 | 原生窗口收到 status=3 后结束；随后 `resolve` 返回 `room.status=4` | 有意控制的上下播测试 |
| 重连后的 cursor/internalExt 兼容 | 仍只有 mock 双连接测试 | 真实异常断线及平台恢复 |
| 异常压缩帧与未知消息 | 0 条畸形；18 条未标准化消息可观测且会话继续。当前版本会把参考清单内的消息标为 `known_opaque` | 真实坏压缩帧 |
| 房间解析与头部 | 直连 `live.douyin.com` 返回 HTTP 200 | 高频请求与限流行为 |
| WebSocket PING 心跳 | mock 集成测试通过 | 真实平台对照试验 |

所有真实客户端输出仅用于进程内统计；没有保存逐条事件，也没有把实时数据写入仓库。当前测试命令使用外部签名 `get_sign` 结果；SDK 运行时仍不依赖 Node.js、Python、Chromium 或外部 JS 解释器。

## 3. 复现步骤

1. 先清除 `HTTP_PROXY`、`HTTPS_PROXY`、`ALL_PROXY` 及对应小写变量，确保直连；需要代理的环境不得使用本报告的端点结果。
2. 运行 `douyin-live-cli resolve <web-room-id>`，核对 `roomId` 与 `status`。
3. 运行 `watch`。默认会直连首页取得服务器 `ttwid`，不需要手动设置：

```powershell
douyin-live-cli watch `
  --room-id <internal-id> `
  --user-unique-id <internal-id> `
  --native-signature `
  --heartbeat-mode binary `
  --max-events 25
```

4. 如果已经有合法的短期凭据，可以通过 `DOUYIN_TTWID` 或 `--ttwid` 显式覆盖。若要测试没有 Cookie 的受控 mock，使用 `--no-auto-ttwid`。不要把凭据放入日志、文档或 shell 历史。
5. 成功后只记录明确获准保留的聚合指标；不得把观众昵称、头像 URL、用户 ID、`sec_uid` 或完整帧提交到仓库。

## 4. 真实脱敏帧夹具流程

1. 单独建立 `fixtures/captured/<YYYY-MM-DD>/`，与 synthetic 目录隔离；必须先有明确采集与入库许可。
2. 清除 Cookie、签名、token、设备标识、观众昵称、头像 URL、用户 ID、`sec_uid` 等个人信息；替换字段必须保持 protobuf wire type 与长度边界，或直接删除整条非必要消息。
3. 每个文件写入 `MANIFEST.json`：采集授权、窗口、方向、method、压缩、原始/脱敏 SHA-256、工具版本和脱敏规则。
4. 对脱敏结果进行二次人工检查，再提交回归测试；不得提交原始抓包。

## 5. 解除其余阻塞所需的用户输入

真实短测已解除“无法连接”的阻塞，以下事项仍需单独输入或授权：

- 同一授权房间的较长测量窗口、受控上下播和异常断线窗口；
- 可长期使用的签名 Provider 地址和认证方式，或调用方已取得的短期测试签名；
- DyHub 对照运行时版本、内核配置和允许的测量窗口；
- 若需保存真实脱敏帧，还需明确允许脱敏后入库的范围。

性能对比方案仍按 [性能报告](./performance-report.md) 第 5 节执行；在完成同窗口对照前，性能结论保持“未验证”。
