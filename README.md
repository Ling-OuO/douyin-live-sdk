# douyin-live-sdk

独立的 Rust 抖音直播弹幕采集 SDK。它负责把直播房间连接和平台事件转换成稳定、可测试的结构化事件，供原生客户端或服务端应用接入。

An independent Rust SDK for collecting Douyin live-room events. It turns room connections and platform messages into stable, testable structured events for native clients and services.

## 项目简介 | Overview

本仓库聚焦直播采集边界，提供房间解析、凭据容器、签名 Provider、WebSocket 会话、Protobuf/gzip 解码、ACK、心跳、重连、去重、背压、事件标准化和 DyHub Webhook 兼容服务。业务应用负责点歌规则、播放状态、叠层、场次和 UI。

This repository focuses on the live-ingestion boundary. It provides room resolution, credential containers, signing providers, WebSocket sessions, Protobuf/gzip decoding, ACKs, heartbeats, reconnects, deduplication, backpressure, event normalization, and a DyHub-compatible webhook service. The host application owns song-request rules, playback state, overlays, sessions, and UI.

## 当前状态

| 阶段 | 状态 | 说明 |
|---|---|---|
| Phase 0 源码审计 | 已完成 | 参考版本、架构、协议差异、兼容契约和许可证矩阵已整理 |
| Phase 1 原生采集内核 | 已实现 | 房间解析、凭据、签名 Provider、WebSocket、gzip/Protobuf、ACK、心跳、重连、去重、背压与标准事件 |
| Phase 2 离线验证 | 已通过 | 测试、Clippy、格式检查、release 构建与 synthetic 微基准 |
| 真实平台连接 | 有限实测 | 仅适用于获得授权的测试房间，线上兼容性仍需持续验证 |

## Workspace

| 路径 | 职责 |
|---|---|
| crates/douyin-live-proto | PushFrame、Response、消息 Protobuf 解码、受限 gzip、ACK/心跳编码 |
| crates/douyin-live-sdk | 房间与会话、凭据、签名抽象、重连、去重、队列、事件、指标及 Webhook |
| crates/douyin-live-testkit | 绑定回环地址的脚本化 WebSocket 服务端 |
| crates/douyin-live-cli | resolve、watch、webhook-server、decode-frame |
| fixtures/synthetic/proto_v1 | 明确标记为 synthetic 的固定协议形测试帧 |

本工作区作为独立仓库发布。下游应用应通过 Git 依赖使用 SDK，不要复制 SDK 源码到自己的项目中。

This workspace is published as a standalone repository. Downstream applications should use the SDK through a Git dependency instead of copying its source tree.

## 构建与验证 | Build and test

要求 Rust 1.80+。

```powershell
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace --all-targets
cargo build --workspace --release
```

CI 在 Windows、macOS、Linux 上执行同一组门禁。

## CLI 用法 | CLI usage

```powershell
cargo run -p douyin-live-cli -- decode-frame fixtures/synthetic/proto_v1/heartbeat.bin
cargo run -p douyin-live-cli -- resolve https://live.douyin.com/<room-id>
cargo run -p douyin-live-cli -- watch --room-id <room-id> --user-unique-id <caller-id> --native-signature
```

查询平台房间和实时采集只应在已获授权的测试环境使用。签名、Cookie、Bearer Token 和真实房间信息只能通过受限环境变量或安全凭据注入，禁止写入源码、文档或提交脚本。

Use room resolution and live collection only in an authorized test environment. Inject signatures, cookies, bearer tokens, and real room information through restricted secrets. Never write them into source files, documentation, or commit scripts.

## 对接方式 | Integration

```toml
[dependencies]
douyin-live-sdk = { git = "https://github.com/Ling-OuO/douyin-live-sdk", rev = "<pinned-commit>" }
```

客户端应固定 rev，升级时显式更新锁定提交并运行完整测试。

Pin rev in downstream applications and update it deliberately after running the full test suite.

## 协议与平台边界 | Boundaries

SDK 负责直播连接、协议解码、事件标准化和采集侧可靠性。它不负责点歌规则、播放控制、OBS 场景、UI 或场次业务。SDK 不捆绑平台签名脚本、混淆 JavaScript 或外部 JS 解释器。

The SDK owns connection, protocol decoding, event normalization, and ingestion reliability. It does not own song-request rules, playback control, OBS scenes, UI, or session business. It does not bundle platform signing scripts, obfuscated JavaScript, or an external JavaScript runtime.

## 文档 | Documentation

架构、兼容性、协议差异、测试、性能、许可证和下游对接文档位于 docs 目录。文档中的路径、账号、凭据和真实运行数据均应保持脱敏。

Architecture, compatibility, protocol, test, performance, license, and integration documents are under docs. Paths, accounts, credentials, and real runtime data must remain sanitized.

## 许可证 | License

新增 SDK 源码采用 [MITNC-1.0](LICENSE)。参考仓库仅用于协议事实、行为契约和架构审计。

The SDK source is released under the [MITNC-1.0](LICENSE). Reference repositories are used for protocol facts, behavior contracts, and architecture research.

[MITNC-1.0](https://github.com/the-shop/mitnc/blob/main/versions/MITNC-1.0/LICENSE)（MIT + NO CLAUDE）适用于本版本的自有部分。再分发须保留版权、许可及第 2 节的排除条款。此前按 MIT 发布的版本仍适用当时的许可。

MIT + NO CLAUDE applies to original work in this revision. Redistributions must preserve the copyright, permission notice and Section 2 exclusion. Earlier MIT releases retain their original terms. Third-party licenses remain unchanged.
