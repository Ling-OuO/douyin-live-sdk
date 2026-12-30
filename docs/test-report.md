# Phase 2 离线测试报告

> 日期：2026-12-29  
> 环境：Windows 11 专业版 Insider Preview、AMD 6 核 12 线程、47.14 GiB 内存  
> 工具链：`rustc 1.101.0 (4fe83d837 2026-12-22)`，`x86_64-pc-windows-gnu`，Rustfmt 与 Clippy 同版本  
> 原项目基准：`zhouzhou-radio-pig@fe013e8bde036a2dbdb12c4b1bb4e602b8ca2108`  
> SDK 工作区：独立 Git 仓库，归档提交与标签见仓库历史

## 1. 结论

- `cargo fmt --all -- --check`：通过。
- `cargo clippy --workspace --all-targets -- -D warnings`：通过，未添加 lint 豁免。
- `cargo test --workspace --all-targets`：**89 passed，0 failed，0 ignored**。
- `cargo build --workspace --release`：通过；release CLI 为 6,102,016 bytes（SHA-256 `65c2aa4c14c28ceb2cd7d359451e4123ad43b5f3c7f486d157ce7cdff0555795`）。
- 原项目 `node --test 开发/tests/danmaku.test.mjs`：**10 passed，0 failed**，仅作为兼容基线，不代表 Rust 实现已验证真实平台。
- 所有 Rust 测试均离线执行；网络与 WebSocket 测试只访问回环地址或本地模拟对象。
- release CLI 离线 smoke：`decode-frame` 正确输出 `{"kind":"heartbeat"}`；本地 `webhook-server` 的 `/health` 与 synthetic chat 请求返回 `auto/request_auto`。
- `fetch_ttwid` 的回环测试只验证读取服务器 `Set-Cookie`。随后一次不设置 `ttwid` 的真实直连 smoke 已完成 WebSocket 握手，但只运行约 6 秒且未收到 Chat，不能替代完整弹幕覆盖或长时间稳定性验证。

这些结果证明本地协议解码、状态机与兼容层行为符合已编写测试，不证明当前平台接口或签名仍然有效。

## 2. Rust 测试清单

| Crate / Test target | 数量 | 主要覆盖 |
|---|---:|---|
| `douyin-live-proto` 单元测试 | 10 | 心跳/ACK 编码、gzip、坏压缩、显式 `none`/禁用 magic 嗅探、解压上限、未知帧类型、未知 method、已知坏 payload、帧大小限制 |
| `douyin-live-proto/tests/room_events.rs` | 9 | Member、Banner、RoomStats、RoomUserSeq、礼物、同步、引导、常驻访客、评论话题、KnownOpaque、坏 payload、字段缺失与额外字段 |
| `douyin-live-proto/tests/synthetic_fixtures.rs` | 4 | 固定 synthetic 帧：心跳、ACK、Chat/FansClub/未知消息、Control=3、坏 gzip |
| `douyin-live-sdk` 单元测试 | 40 | 房间解析/状态、凭据脱敏、服务器 `Set-Cookie` ttwid 获取及缺失 Cookie 报错、去重、重连退避、有限队列、原生 Chat 到点歌路由适配、路由规则（含 badge 不截断）、Rust 原生签名固定向量/计数器、签名 Provider 脱敏、Webhook 引擎 |
| `douyin-live-sdk/tests/room_http.rs` | 1 | 本地 HTTP 下首页 Cookie 预热、ttwid 带入 enter、Referer 与房间响应解析 |
| `douyin-live-sdk/tests/session_integration.rs` | 11 | gzip Chat/User/FansClub 标准化、房间动态混合帧、ACK、binary/WS PING 心跳、静默超时、连接超时、握手拒绝/异常断线重连、重复消息、坏帧/未知消息、上下播转换 |
| `douyin-live-sdk/tests/webhook_http.rs` | 3 | 实际 HTTP 下 HMAC 接受/篡改/缺失、去重、非 chat 忽略、health、CORS、secret 不泄露与 2 MiB 请求体上限 |
| `douyin-live-testkit` 单元测试 | 3 | 脚本化帧发送、客户端帧记录、拒绝首连并接受重连、Ping/Pong |
| `douyin-live-cli` 单元测试 | 7 | 子命令参数、签名来源互斥、凭据不泄露、hex 解码、心跳 JSON、房间引用 |
| `douyin-live-cli/tests/decode_room_events.rs` | 1 | decode-frame 八类房间动态 JSON 契约与隐藏用户省略 |
| **合计** | **89** | |

## 3. 需求到测试的映射

| 要求 | 证据 | 状态 |
|---|---|---|
| Protobuf 解码回归 | proto 单元测试与固定 fixture 测试 | 通过（synthetic schema） |
| gzip 与错误压缩帧 | `corrupt_gzip_is_explicit_error`、`corrupt_and_unknown_inputs_are_observable_without_stopping_session` | 通过 |
| 房间 HTTP/凭据预热 | `room_resolver_warms_cookie_and_sends_room_headers` | 通过（本地 HTTP） |
| ACK 内容 | `wait_for_ack` 解码客户端回帧并断言 `log_id` 与 `internalExt` | 通过（mock server） |
| 心跳 | binary `PushFrame(hb)` 与 WebSocket PING 两种模式 | 通过（mock server） |
| 连接超时 | 本地 TCP 监听但不应答握手，60 ms 超时并产生脱敏 Error 事件 | 通过 |
| 握手失败重连 | 首次 HTTP 503 后重试成功，错误原因不含请求 URL/签名 | 通过 |
| 异常断线重连 | 1011 关闭后第二连接继续投递并最终收到 Control=3 | 通过 |
| 重复消息 | 相同 `msg_id` 只输出一次并计数 | 通过 |
| 未知消息与坏 message payload | 事件、指标和会话继续运行 | 通过 |
| 上下播状态切换 | Connecting → Live → Ended；Control=3 不再重连 | 通过（连接态推导） |
| Webhook 兼容 | Rust 单元/HTTP 测试，以及原项目 Node 基线 10 项 | 通过 |
| Webhook 传输保护 | 2 MiB 上限返回 413；5 秒正文读取超时路径已实现 | 通过（上限已自动化；超时由代码路径约束） |
| 凭据/签名脱敏 | Provider Debug、错误、连接状态事件与日志路径不输出 Cookie/Token/签名 URL | 通过（本地拒绝与超时用例） |
| synthetic fixture 溯源 | `fixtures/synthetic/proto_v1/MANIFEST.json`、README、SHA-256 | 已建立 |
| 模拟 WebSocket 服务端 | `douyin-live-testkit` | 已建立 |
| 实时连接与协议行为 | 2026-12-29 授权房间直连实测：外部签名路径约 41 秒收到 33 帧、26 条消息、5 条聊天；Rust 原生签名约 566 秒收到 193 帧、112 条消息、37 条聊天、137 次 ACK、56 次 binary 心跳、0 次重连、0 条畸形消息，并正确处理下播 status=3 | **有限实测通过**，不保存或提交真实原始帧 |
| DyHub/Rust 实机性能对比 | 无真实会话与可重复负载 | **阻塞** |
| Windows/macOS/Linux CI | `.github/workflows/ci.yml` 已配置 | 仅本机 Windows 已执行；托管 CI 尚未运行 |

## 4. Synthetic fixture 清单

夹具由 `cargo run -p douyin-live-proto --example generate_synthetic_fixtures -- fixtures/synthetic/proto_v1` 生成，清单明确声明 `realPlatformCapture: false`。

| 文件 | SHA-256 |
|---|---|
| `heartbeat.bin` | `a4be3b915d19773f9384dc7434784dc5e47c3293cac043c23cf86e61d5a2391b` |
| `ack.bin` | `bce73f315eb9ffc8f1c89e9a2539ef57af600c3f176d4e28e91e88dad9e0a222` |
| `response_chat_gzip.bin` | `4ffa4ec377f42e0607b00b30935e86420bc0a377bdacecb4714fd3911656796d` |
| `response_control_ended_gzip.bin` | `18250c6bf4a7af2bb98bca0748983534b006a671b14fa9362f7ce3986b210ef1` |
| `invalid_gzip.bin` | `181d8ca7ba593a94aed83356954ce1d9da0dc03e7d74844e5e6ea79c0c93e18f` |
| `response_room_events_gzip.bin` | `89d820db68def66e14dbb6726bb45421e8baee221213d8299b62d499af7ad97cb` |

这些文件没有经过真实连接生成，也不能命名为“真实样本”。授权条件下应另建 `fixtures/captured/<date>/`，保存许可依据、脱敏步骤、环境、采集窗口与逐文件哈希。

## 5. 原项目只读基线

执行命令：

```powershell
cd <legacy-project>
node --test 开发/tests/danmaku.test.mjs
```

结果：10 项全部通过，覆盖指令解析、软优先级、队列满/锁定、3 秒去重、DyHub HMAC/adapter、自动通过开关、仅粉丝团、每人上限、重复歌策略和油猴 badge 契约。

原项目 HEAD 保持 `fe013e8bde036a2dbdb12c4b1bb4e602b8ca2108`；运行测试未修改文件。工作区原先存在的 `使用/hotkeys/keys.ahk` 未提交改动保持原样，SDK 未读取或覆盖该文件内容。

## 6. 未验证与不放宽门禁

1. 模拟服务端不校验线上真实签名、Cookie 字段要求或平台服务端对心跳的偏好；授权房间的短时实测只覆盖一次 binary 心跳会话，未覆盖 WebSocket PING、异常断线重连或下播转换。
2. JSON 字段和 proto tag 来自公开实现审计；未知/冲突项未被测试包装成“已确认”。
3. `cargo test` 与 Clippy 全部通过后才接受交付；若未来 CI 在另一平台失败，应修复实现或环境，不放宽 `-D warnings`、忽略测试或删除断言。
4. GitHub 托管 CI 的 macOS/Linux 结果尚无可引用运行记录；不得把本地 Windows 结果写成三平台实跑通过。

## 7. 复现

```powershell
$env:PATH = "<cargo-bin>;<mingw-bin>;$env:PATH" # Windows GNU 工具链需要
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace --all-targets
cargo build --workspace --release
```

非 Windows GNU 环境不需要额外 MinGW 路径。CI 使用各平台 stable host 与相同 Cargo 命令。
