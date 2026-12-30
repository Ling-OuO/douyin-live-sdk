# Rust 原生 WebSocket 签名

SDK 提供 `douyin_live_sdk::signing::NativeWebSocketSigningProvider`，用于在不启动 Node.js、Python、Chromium、QuickJS 或其他 JavaScript 运行时的情况下生成当前抖音直播 WebSocket 查询参数 `signature`。

## 实现范围

- 规范化 `live_id`、`aid`、`version_code`、`webcast_sdk_version`、`room_id`、`user_unique_id` 等签名输入。
- 对规范化字符串计算 MD5，生成 `X-MS-STUB`。
- 对 stub 字节再次计算 MD5，构造 10 字节 payload。
- 使用单字节 RC4、模式标志和固定自定义 Base64 字符表生成 16 字符结果。
- 每个 Provider 维护独立的 6 位计数器，连接重试时重新签名。
- 随机字段来自进程随机源，`0xff` 按协议实现排除在 payload/key 随机值之外。

默认 `webcast_sdk_version` 为 `1.0.14-beta.0`，与当前 `Session::default_query` 保持一致。需要其他版本时使用 `with_sdk_version`，并确保 URL 查询参数与签名输入使用同一版本。

## 使用方式

```rust
use std::sync::Arc;
use douyin_live_sdk::session::{Session, SessionConfig};
use douyin_live_sdk::signing::NativeWebSocketSigningProvider;

let signer = Arc::new(NativeWebSocketSigningProvider::new());
let config = SessionConfig::new(
    "<internal-id>",
    "<internal-id>",
    signer,
);
let (_session, _events) = Session::new(config);
```

CLI 使用 `--native-signature`。真实连接默认会直连 `https://live.douyin.com/` 获取服务器签发的 `ttwid`，无需用户手动设置，也不会随机生成。可以用 `--ttwid` 或 `DOUYIN_TTWID` 显式覆盖，`--no-auto-ttwid` 仅用于受控 mock。获取失败会明确报错。仍需让 `user_unique_id` 与查询和签名输入保持一致。

## 验证

实现包含两个公开参考向量，结果分别为：

```text
SignWithValues(704f436b2558b0d7a1c7e758527dd8f1, 1, true, 63, 63)
6pt0VC0aRZDP7n07

SignWithValues(704f436b2558b0d7a1c7e758527dd8f1, 0, false, 0, 6)
fD+evFuzasjOC8Uu
```

2026-12-29 在授权房间 `<web-room-id>` 进行了一次直连窗口。使用合法短期 `ttwid` 后，原生签名持续约 566 秒，收到 193 帧、112 条消息、37 条聊天，发送 137 次 ACK 和 56 次 binary 心跳，0 次重连、0 条畸形消息，并在 `ControlMessage.status=3` 后结束。这个窗口证明当前实现路径可以工作，不能替代不同账号、长时间稳定性或平台升级后的兼容性验证。

## 来源和边界

实现依据公开项目和公开协议行为进行独立重写，没有复制 Go、JavaScript、AGPL 或来源不明的签名源码，也没有把签名脚本放入仓库。公开平台文档没有承诺网页直播 WSS 签名算法，平台升级可能使实现失效。发生握手失败时应记录实际错误并切换到调用方明确配置的 Provider，不应把外部脚本结果当作原生签名结果。
