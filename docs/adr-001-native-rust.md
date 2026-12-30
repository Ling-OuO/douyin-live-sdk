# ADR-001：采用 Rust 原生采集内核与可替换签名 Provider

> 状态：Accepted（架构决策）  
> 日期：2026-12-29  
> 决策范围：抖音直播弹幕采集 SDK、CLI 与兼容层  
> 关联：[architecture.md](architecture.md)、[protocol-matrix.md](protocol-matrix.md)、[compatibility.md](compatibility.md)、[license-matrix.md](license-matrix.md)

## 1. 背景

`zhouzhou-radio-pig` 当前通过 DyHub 获取抖音弹幕。审计显示：

- DyHub 默认 browser 内核依赖 Node.js、Playwright 与系统 Chrome/Chromium。
- DyHub lightweight 内核依赖 Node.js `vm` 执行第三方签名脚本。
- JunLive 虽采用 Rust/Tokio，但通过 QuickJS 执行字节跳动专有 `sign.js`，且缺少 ACK、去重和背压。
- WebFetcher 提供较完整 ACK/下播证据，但依赖 Python、Node/MiniRacer 和 AGPL/权属不清脚本。
- 其他参考实现分别在状态机、Provider、字段归一化或观测性上有价值，但均不能直接满足跨平台原生与许可证边界。
- 公开实现间对心跳、ACK 头来源、房间状态枚举和控制消息字段名存在冲突，必须通过独立测试与授权实机样本验证。

目标是先建立协议正确、错误可诊断、资源有界且可测试的内核，再考虑性能优化和宿主替换。

## 2. 决策

采用独立 Rust Workspace 实现采集内核，并通过 `SigningProvider` 暴露签名边界，同时提供不依赖外部运行时的 Rust 原生 WebSocket 签名实现。

### 2.1 Workspace 分层

```text
douyin-live-proto    纯协议编码/解码与限额
douyin-live-sdk      房间、凭据、签名、会话、事件、队列、路由、Webhook
douyin-live-testkit  模拟 WebSocket 服务端与故障注入
douyin-live-cli      实时 JSON、房间解析、Webhook 服务
```

协议 crate 不依赖网络或宿主业务；SDK 不依赖 CLI；testkit 只作为测试依赖；CLI 负责组合而非承载核心逻辑。

### 2.2 运行时技术

- 异步运行时：Tokio。
- WebSocket：`tokio-tungstenite`，TLS 使用 rustls/webpki-roots。
- Protobuf：`prost` 与独立维护的最小 schema。
- gzip：`flate2`，使用流式读取与解压上限。
- HTTP：`reqwest`，用于房间查询与外部签名 Provider。
- Webhook 服务：`axum`。
- CLI：`clap`。
- 日志：`tracing`，stdout 数据流与 stderr 诊断分离。

不引入 Node、Python、Chromium、QuickJS、V8 或外部 JS 解释器作为默认运行时依赖。

### 2.3 签名边界

核心提供：

- `NoopSigningProvider`：仅测试或显式受控直连。
- `StaticSigningProvider`：测试或调用方明确注入的短期材料。
- `HttpSigningProvider`：调用用户自有签名服务。
- `NativeWebSocketSigningProvider`：独立实现当前 WebSocket `signature` 字节算法，不携带脚本或 JS 解释器。
- `SigningProvider` trait：允许未来接入经审查的本地或远程实现。

核心不捆绑任何混淆 JS、第三方签名脚本或来源不明资产。原生签名失效必须是显式错误，不静默回退到浏览器或脚本引擎。

### 2.4 协议策略

- 默认二进制 `PushFrame(hb)` 心跳，并保留 WS PING 模式。
- `need_ack` 为真时发送原 `log_id` 与 `Response.internal_ext` 的 ACK。
- 严格 gzip 与大小上限，不回退损坏压缩数据。
- 未知 payloadType/method 与已知 payload 损坏分别建模。
- 房间状态只对证据一致的值做映射；冲突值保留原始数据并归为 Unknown。
- 重连使用可配置指数退避、jitter、端点轮换和稳定重置。
- 事件去重有容量/TTL；队列有界；所有丢弃和协议异常可计数。

### 2.5 兼容层

- 入站 DyHub Webhook 对原始 body 验 HMAC-SHA256。
- 只处理 `chat`，保持表情占位清理、昵称/徽章/时间归一化。
- 指令解析与软优先级作为纯函数/状态输入输出移植并回归。
- SDK 不接管歌单、OBS、自动开播、队列持久化或热键。

## 3. 备选方案

### 3.1 方案 A：直接复用 DyHub

优点：现成事件与 Webhook 契约，宿主已集成。

缺点：

- browser 内核依赖 Node/Chrome。
- lightweight 内核依赖 Node VM 与 AGPL 签名脚本。
- 协议错误多处静默、无界背压与 Webhook 重试缺口。
- 无法作为 Windows/macOS/Linux 原生助手基础设施。

结论：保留其契约作为兼容目标，不采用其运行时。

### 3.2 方案 B：移植 JunLive Rust 实现

优点：已有 Tokio/WebSocket/gzip/Protobuf 骨架。

缺点：

- QuickJS + 专有 `sign.js` 不满足原生与授权约束。
- 缺少 ACK、去重、有限队列、下播状态。
- gzip 失败静默回退，协议错误不可观测。
- 签名与连接上下文绑定，难以替换 Provider。

结论：仅参考结构思想，不复制代码或签名资产。

### 3.3 方案 C：Python/Node 侧车采集器

优点：可复用参考实现，开发初期较快。

缺点：违反运行时约束；跨平台分发需要多套解释器/依赖；资源占用、启动和故障面更大；仍不能解决签名授权。

结论：拒绝作为 SDK 默认实现；仅可作为经授权的独立测试/研究工具。

### 3.4 方案 D：只用浏览器旁观

优点：无需自管签名。

缺点：依赖 Chrome/CDP/Node，无法独立跨平台嵌入；页面崩溃/登录态/profile 复杂；资源开销高；平台页面变更脆弱。

结论：不进入核心 SDK。

## 4. 结果与权衡

### 4.1 正面结果

- 运行时无外部解释器，部署边界清晰。
- 协议、签名、房间解析和宿主业务可分别测试和替换。
- 错误分类、限额、指标与背压适合长期运行。
- 模拟服务端可稳定覆盖 ACK、心跳、重连、重复与坏帧。
- Webhook 兼容层可先用本地测试对齐原项目，再在授权环境验证。

### 4.2 成本与风险

- 需要自行维护最小 Protobuf schema 与字段版本。
- 不捆绑签名意味着默认无法连接真实平台；必须由合法 Provider 提供能力。
- 当前协议结论来自公开源码，仍可能与真实服务漂移。
- 跨平台 CI 只能证明构建与模拟行为，不能替代真实连接测试。
- 依赖许可证、根 LICENSE 与供应链审计仍需在发布前完成。

## 5. 安全与隐私要求

1. 凭据 Debug 脱敏，日志不输出 Cookie/Token/签名 query。
2. Webhook HMAC 使用原始 body 和常量时间比较。
3. 请求体、帧与解压均有大小上限。
4. 真实测试只使用自有或明确授权直播间，并遵守平台规则。
5. fixture 必须脱敏；原始采集与公开测试资产分离。
6. 不将 Java 参考仓 `.env.example` 中疑似凭据写入配置或测试。

## 6. 验证策略

按证据强度递增：

1. 协议单元测试：编码、字段、限额、错误。
2. SDK 单元测试：房间、签名、去重、退避、队列、路由。
3. mock WebSocket：ACK、心跳、异常断线、重连、重复、坏帧、上下播。
4. 本地 HTTP Webhook：HMAC、过滤、兼容响应与路由。
5. 原项目 Node 测试作为行为基线。
6. 授权直播间取得脱敏真实帧并回放。
7. 授权真实连接与事件完整性验证。
8. 最后进行固定环境的 DyHub/Rust CPU、RSS、延迟和完整性比较。

每一步都必须保存实际命令、工具链、平台与输出；失败不得通过降低门禁解决。

## 7. 实施约束

- Rust edition 2021，最低工具链按 Workspace `rust-version` 管理。
- 必须通过 `cargo fmt --check`、严格 `clippy`、workspace 测试和三平台 CI。
- 新公开 API 应保留结构化错误与可观测指标。
- 修改协议行为必须同时增加 fixture/回归测试并更新本 ADR 或协议矩阵。
- 不因性能优化牺牲限额、取消、错误分类或停止语义。

## 8. 未决事项

以下事项不改变“原生 Rust 内核”决策，但阻止宣称长期、全量真实兼容：

1. 完成更长时间窗口的原生签名验证，并取得可长期调用的合法凭据；2026-12-29 已完成一次原生签名短测，另有外部签名对照短测。
2. 继续验证 WebSocket PING、不同心跳间隔、ACK header 变体、房间状态和 `ControlMessage.status=3`；binary 心跳与 `Response.internal_ext` ACK 路径已有一房短测。
3. 取得经许可的脱敏真实帧并建立回归样本；短测未保存原始帧。
4. 确认登录态与匿名态事件能力差异。
5. 完成 DyHub/Rust 真实性能对比。
6. 完成依赖许可证、根 LICENSE 和第三方声明。

## 9. 重新评估触发条件

出现以下任一情况时重新评估本 ADR：

- 平台规则或授权要求明确禁止自建连接/外部 Provider。
- 原生 WebSocket/Protobuf 实现长期无法满足授权实机验证。
- 合法签名 Provider 只能通过浏览器或外部 JS 运行时交付，且宿主无法接受该边界。
- 协议变化使原生实现维护成本持续高于受支持的原生采集组件。

即使重新评估，也不得在未解决许可证与运行时约束前复制参考仓库的签名脚本。

