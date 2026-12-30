# Phase 2 性能报告

> 日期：2026-12-29  
> 结论性质：**合成解析微基准**；不是抖音线上性能，也不是 DyHub/Rust 对比

## 1. 真实性能对比状态：阻塞

任务要求的 DyHub 与 Rust CPU、RSS、端到端延迟及事件完整性对比尚未执行。2026-12-29 已用一个授权房间完成 Rust 短时直连（33 帧、26 条消息、约 41 秒），但该会话不是双实现对照，原因如下：

1. 尚未建立同一窗口内的 DyHub 对照进程与可审计事件基准清单，因而没有可信的“完整性分母”。
2. 测试期外部签名可用于短测，但没有可长期稳定调用的调用方签名 Provider；本项目不捆绑第三方签名脚本。
3. 未保存逐条真实事件或原始帧；在取得相应许可前，不能把观众标识与完整帧作为公开基准资产。
4. DyHub 的 browser 内核还涉及 Chromium/Playwright 资源边界，若使用不同内核（lightweight）比较也必须单独标注，不能混写。

因此本报告**不提供**“Rust 比 DyHub 快/省多少”的结论，也不虚构 RSS、CPU 占用率或端到端延迟。

## 2. 已执行的 Rust synthetic 解析基准

基准程序：`crates/douyin-live-proto/examples/decode_benchmark.rs`  
固定输入：`fixtures/synthetic/proto_v1/response_chat_gzip.bin`（368 bytes）  
单次工作：解码 gzip `PushFrame` → `Response`，再解码 3 条已知消息与 1 条未知消息。  
参数：1,000 次预热，随后 100,000 次采样；release profile；延迟仅计算内存中同步解析。

| 运行 | 总耗时 | 吞吐 | 平均 | P50 | P95 | P99 | 最大 |
|---:|---:|---:|---:|---:|---:|---:|---:|
| 1 | 774.12 ms | 129,179 frame/s | 7.71 µs | 7.30 µs | 10.60 µs | 12.70 µs | 99.40 µs |
| 2 | 803.58 ms | 124,443 frame/s | 8.01 µs | 7.40 µs | 11.30 µs | 13.20 µs | 134.80 µs |
| 3 | 787.54 ms | 126,977 frame/s | 7.85 µs | 7.30 µs | 10.80 µs | 13.50 µs | 8,638.70 µs |

观察范围限定为这三次本机运行：吞吐约 12.4–12.9 万帧/秒，平均约 7.7–8.0 µs/帧，P95 约 10.6–11.3 µs/帧。第三次最大延迟出现约 8.64 ms 的单次离群值，P99 仍为 13.5 µs，不能据此推断线上尾延迟。它包含分配、gzip 解压与四次消息解码，不包含 TLS、WebSocket I/O、Tokio 调度、JSON 输出、去重、队列或人工采集。

## 3. 环境

- OS：Windows 11 专业版 Insider Preview
- CPU：x86_64`，6 核 12 线程
- 可见内存：47.14 GiB
- 工具链：`rustc 1.101.0 (4fe83d837 2026-12-22)`
- 目标：`x86_64-pc-windows-gnu`
- 构建：`cargo build --workspace --release`，workspace 配置 `lto = "thin"`、`codegen-units = 1`

该 CPU 为工程样本，故数据只用于本仓库回归比较，不应外推到生产主机。

## 4. 复现

```powershell
cargo build --release -p douyin-live-proto --example decode_benchmark
.\target\release\examples\decode_benchmark.exe 100000
```

输出 JSON 自带警告字段：`Synthetic parser microbenchmark only; not a live Douyin or DyHub comparison.`

## 5. 解阻后的完整测量方案

1. 仅在自有或明确授权的直播间运行，记录授权与时间窗口。
2. DyHub browser 与 lightweight 内核分开测试；Rust 使用同一签名、Cookie 条件和房间。
3. 监控 15–30 分钟，固定采样周期，至少三组轮转顺序以降低时间漂移。
4. CPU：进程树累计 CPU 时间与 CPU%；RSS：工作集/常驻集峰值与 P95。
5. 延迟：每个事件以服务端/回放注入时间戳为起点，记录接收端时间戳；分别报告网络、解析、业务路由、Webhook 投递。
6. 完整性：以原始帧中可重复计算的已知/未知 message method 清单为分母，比较输出事件集合、ACK、丢弃计数与重连边界。
7. 保存原始结果、脚本、负载与会话哈希；如签名、房间状态或平台返回变化导致无法对齐，标记试验无效而不是挑选有利片段。

在完成以上步骤前，所有性能结论栏必须保持“未验证”。
