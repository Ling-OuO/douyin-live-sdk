# Rust 依赖许可证审计

> 日期：2026-12-29  
> 输入：`Cargo.lock` 与 `cargo metadata --format-version 1 --locked`  
> 性质：工程扫描，不构成法律意见

## 1. 结论摘要

- 跨全部 target/feature 的解析图共 **231** 个注册表包（不含本工作区 4 个包）。
- 231 个包的 Cargo 元数据均提供 SPDX license 表达式，**0** 个为缺失/未知声明。
- 未发现必须按 AGPL/GPL 使用的依赖。
- `r-efi 7.2.0` 的表达式为 `MIT OR Apache-2.0 OR LGPL-2.1-or-later`，可按 MIT/Apache-2.0 选择；发布前仍需保存实际 `LICENSE*` 文本与 notice。
- 直接依赖均为宽松许可证（MIT、Apache-2.0、BSD-3-Clause 或其并列组合）。
- 依赖图没有 Node.js、Python、Chromium、QuickJS 或参考仓库签名脚本。

`cargo metadata` 的 license 字段来自各 crate 的包元数据，并非对上游文件逐项法务确认；正式发布前仍应生成 SBOM、读取实际许可证文件并完成组织要求的法律复核。

## 2. 许可证表达式分布

| 表达式 | 包数 |
|---|---:|
| `MIT OR Apache-2.0` | 137 |
| `MIT` | 35 |
| `Unicode-3.0` | 18 |
| `Apache-2.0 OR MIT` | 9 |
| `MIT/Apache-2.0` | 4 |
| `Unlicense OR MIT` | 3 |
| `Apache-2.0` | 3 |
| `Apache-2.0 WITH LLVM-exception OR Apache-2.0 OR MIT` | 3 |
| `ISC` | 2 |
| `Apache-2.0 OR ISC OR MIT` | 2 |
| `BSD-2-Clause OR Apache-2.0 OR MIT` | 2 |
| `CDLA-Permissive-2.0` | 2 |
| `MIT OR Apache-2.0 OR LGPL-2.1-or-later` | 1 |
| `MIT OR Zlib OR Apache-2.0` | 1 |
| `MIT OR Apache-2.0 OR Zlib` | 1 |
| `(MIT OR Apache-2.0) AND Unicode-3.0` | 1 |
| `Zlib` | 1 |
| `BSD-3-Clause` | 1 |
| `Apache-2.0 OR BSL-1.0` | 1 |
| `Apache-2.0 AND ISC` | 1 |
| `0BSD OR MIT OR Apache-2.0` | 1 |
| `MIT AND BSD-3-Clause` | 1 |
| `Zlib OR Apache-2.0 OR MIT` | 1 |
| **合计** | **231** |

`AND` 表达式表示两个许可证义务同时适用；`OR` 表示分发时需按所选许可证保留对应义务。`CDLA-Permissive-2.0` 通常来自 Unicode 数据相关依赖，发布前应与 `Unicode-3.0` 文本一并归档。

## 3. 工作区直接依赖

### `douyin-live-proto`

| Crate | 解析版本 | 声明许可证 |
|---|---|---|
| `flate2` | 1.2.0 | MIT OR Apache-2.0 |
| `prost` | 0.13.5 | Apache-2.0 |
| `serde` | 1.0.230 | MIT OR Apache-2.0 |
| `thiserror` | 2.0.27 | MIT OR Apache-2.0 |

测试/示例另用 `serde_json`、`tempfile`、`flate2` 与 `prost`，许可证仍在上述宽松集合内。

### `douyin-live-sdk`

| Crate | 解析版本 | 声明许可证 |
|---|---|---|
| `async-trait` | 0.1.95 | MIT OR Apache-2.0 |
| `axum` | 0.7.9 | MIT |
| `fastrand` | 2.5.0 | Apache-2.0 OR MIT |
| `futures-util` | 0.3.34 | MIT OR Apache-2.0 |
| `hex` | 0.4.3 | MIT OR Apache-2.0 |
| `hmac` | 0.12.1 | MIT OR Apache-2.0 |
| `regex` | 1.13.2 | MIT OR Apache-2.0 |
| `reqwest` | 0.12.28 | MIT OR Apache-2.0 |
| `serde` | 1.0.230 | MIT OR Apache-2.0 |
| `serde_json` | 1.0.157 | MIT OR Apache-2.0 |
| `sha2` | 0.10.9 | MIT OR Apache-2.0 |
| `subtle` | 2.6.1 | BSD-3-Clause |
| `thiserror` | 2.0.27 | MIT OR Apache-2.0 |
| `tokio` | 1.55.1 | MIT |
| `tokio-tungstenite` | 0.24.0 | MIT |
| `tracing` | 1.0.45 | MIT |
| `url` | 2.5.9 | MIT OR Apache-2.0 |

测试另用 `douyin-live-proto`（同工作区）、`douyin-live-testkit`（同工作区）、`flate2`、`prost` 与 `tempfile`。

### `douyin-live-testkit`

`futures-util`、`thiserror`、`tokio`、`tokio-tungstenite`。

### `douyin-live-cli`

`clap 4.6.10`、`serde`、`serde_json`、`tokio`、`tracing`、`tracing-subscriber 0.3.24`，均声明 MIT 或 MIT/Apache-2.0。

## 4. 需跟踪项

| 项 | 当前处置 |
|---|---|
| `r-efi 7.2.0` 的 LGPL 备选分支 | 选择 MIT 或 Apache-2.0 分支；发布包附许可证文本，不依赖 LGPL 分支 |
| `CDLA-Permissive-2.0` / `Unicode-3.0` | 保留数据/代码许可与归属文本，由发布清单检查 |
| `Apache-2.0` 与 `Apache-2.0 WITH LLVM-exception` | 保留 NOTICE（如有）、许可证文本及修改声明 |
| Cargo 元数据可能漏写文件级例外 | 发布前运行 `cargo deny` 或等价工具并检查实际包内 `LICENSE*` |
| 平台条件依赖 | 本图包含 Windows/macOS/Linux 与 wasm 条件包；实际产物应按 target 再生成 SBOM |

## 5. 复现与后续门禁

```powershell
cargo metadata --format-version 1 --locked
```

将 JSON 中 `packages[]` 的 `name`、`version`、`license`、`license_file`、`repository` 过滤掉 `source == null` 的工作区包后，按许可证表达式统计即可得到本报告摘要。

发布前建议新增并固定以下门禁：

1. `cargo deny check licenses advisories bans sources`；
2. 生成 CycloneDX 或 SPDX SBOM；
3. 把所选 `OR` 分支与随附 `LICENSE*` 文本写入发行包 `THIRD_PARTY_NOTICES`；
4. 任何新增 copyleft、source-available 或缺失许可证依赖必须人工审批，不得自动加入。
