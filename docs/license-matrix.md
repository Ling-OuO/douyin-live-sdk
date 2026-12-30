# 源码来源与许可证矩阵

> 状态：Phase 0 工程合规审计  
> 日期：2026-12-29  
> 性质：工程风险判断，不构成法律意见  
> 原则：根仓库许可证不自动覆盖其中来源不明的第三方文件或算法移植

## 1. 结论摘要

1. 本项目可以吸收各参考仓库的协议事实、行为契约与设计思想，但不得直接复制来源不清或 copyleft/专有资产。
2. DyHub 主仓为 MIT，但其 `third_party/douyin-sign/*.js` 来自 AGPL-3.0 上游，`acSignature()` 明确移植自 AGPL 代码，`emoji.js` 上游无明确许可证。
3. JunLive 的 MIT 明确排除字节跳动专有 `sign.js`；`a_bogus` 原生实现的来源与授权边界仍需单独确认。
4. WebFetcher 整体 AGPL-3.0，且部分混淆 JS 与 proto 原始权属不清；不得整文件或实质代码复制。
5. Go、TS 与 Toolkit 的混淆签名脚本均不能因根目录 MIT/ISC/AGPL 声明而自动视为可复用。
6. Java 仓库明确采用外部签名 Provider，设计可参考，但 `.env.example` 含疑似真实凭据，必须视为泄露且禁止使用。
7. 新 SDK 已在根目录添加 MITNC-1.0 `LICENSE`；Rust 依赖已按 `Cargo.lock` 完成初次元数据扫描（见 `docs/dependency-licenses.md`），正式 SBOM/逐文件法务复核仍属发布前事项。

## 2. 固定版本

| 仓库 | 默认分支 | 固定 Commit SHA | 根许可证声明 |
|---|---|---|---|
| `zhouzhou-radio-pig` | 本地项目 | `fe013e8bde036a2dbdb12c4b1bb4e602b8ca2108` | MIT（仅自有代码，另见第三方声明） |
| `xinyuzjj/junlive` | `master` | `4ebe16dd5e3c78014d6006dda4b8b89177511852` | MIT，但 LICENSE 排除第三方 `sign.js` |
| `saermart/DouyinLiveWebFetcher` | `main` | `40a904bdb0561a5a9c958a95634a29681cc4fbf4` | AGPL-3.0 |
| `ymstar/dyhub` | `main` | `441276b6cd11262092c1a31868566c8fa4c74a23` | MIT 主仓 |
| `jwwsjlm/douyinLive` | `main` | `c79f2ee64603141f8aa1b47d93b7d8a05037a0c0` | MIT |
| `adseng/dy-comment-cast` | `master` | `31c89a77d1d16c7d0eab45ed6c1a1e04b8c133b2` | 无根 `LICENSE`；`package.json` 仅写 ISC |
| `chuanyue98/douyin-live-toolkit` | `main` | `4b4b7c1e09adf7e8a62b232f2768484836f070f7` | AGPL-3.0 |
| `lulajax/DouyinLiveJava` | `main` | `b812242787ae9b5f4bbbf4e2239e4eec43318119` | MIT |
| `opedium/douyin-live-proto` | `master` | `d3b2d9c05513e3a34096c28f1213a171ce882b5e` | MIT |

上述版本均来自三份固定提交审计报告。参考仓库当前维护状态和 issue 详见 `docs/research/`。

## 3. 仓库级矩阵

| 来源 | 可安全参考 | 高风险/禁止直接复用 | 本项目处理 |
|---|---|---|---|
| `zhouzhou-radio-pig` | 宿主 MIT 自有代码、Webhook 契约、弹幕测试 | 其 DyHub 子模块及第三方字体/插画/依赖不在 MIT 范围内 | 只读审计；不修改歌单/OBS/状态机；新增独立 SDK |
| JunLive | Tokio/WS/gzip 分层、多 host 思路、房间查询字段 | `danmaku/sign.js` 为字节跳动专有；`douyin_a_bogus.rs` 来源边界需复核 | 独立设计；不复制签名/算法代码 |
| WebFetcher | 协议事实、ACK/Control/FansClub 字段线索 | 整体 AGPL；混淆 JS、`ac_signature.py`、混合来源 proto | 不复制文件或实质实现；仅记录行为证据 |
| DyHub | 事件契约、Webhook HMAC、重连/状态测试思路 | `third_party/douyin-sign/*.js` AGPL；`acSignature()` AGPL 上游移植；`emoji.js` 无明确许可 | 不复制签名、移植函数或表情表；独立实现 |
| Go `douyinLive` | 状态机、Provider、gzip 限额、双确认、测试组织 | `webmssdk.js` 为抽取修改的平台混淆脚本；原生逆向签名来源风险高 | 只吸收设计模式；不复制 JS/逆向实现 |
| TS `dy-comment-cast` | 最小流程与反面故障清单 | 无根许可证；`sign.js` 来源不明；proto 无独立来源说明 | 不复制 |
| Toolkit | 字段归一化、未知消息观测、作者状态观察 | AGPL 整体；vendor 脚本/proto；混淆 JS 上游权属仍不清 | 只记录观察并待实机验证，不复制 |
| Java `DouyinLiveJava` | 外部签名 Provider 契约、礼物连击聚合思路 | proto 来源未说明；`.env.example` 疑似泄露 Key | 独立设计 Provider；不使用 Key；不复述值 |
| `opedium/douyin-live-proto` | 82 个 Wire method 名称清单、公开字段参考和脱敏样本索引 | 只固定协议参考提交；不把其完整 schema 整文件复制进 SDK | 仅提取 method 清单和协议事实，手写最小字段映射；MIT 许可证已记录 |

## 4. 文件/资产级高风险清单

| 资产 | 所在来源 | 证据 | 风险等级 | 处置 |
|---|---|---|---|---|
| `danmaku/sign.js` | JunLive | LICENSE 明示字节跳动专有、不在 MIT 范围 | 高 | 禁止复制、内嵌、执行或分发 |
| `douyin_a_bogus.rs` | JunLive | 位于 MIT 仓库，但算法来源/独立创作边界未审计 | 中高 | 不移植；若采用先完成授权审查 |
| `sign.js` / `sign_v0.js` / `webmssdk.js` / `a_bogus.js` | WebFetcher | 位于 AGPL 仓；混淆且上游权属可能不清 | 高 | 禁止复制 |
| `ac_signature.py` | WebFetcher | AGPL；算法来源未单独说明 | 高 | 不复制 |
| `third_party/douyin-sign/a_bogus.js` | DyHub | README 声明来自 WebFetcher；SHA-256 `0c3d...1bf0` | 高 | 禁止复制/捆绑 |
| `third_party/douyin-sign/sign.js` | DyHub | README 声明来自 WebFetcher；SHA-256 `81fb...ff5d` | 高 | 禁止复制/捆绑 |
| `acSignature()` | DyHub `lightweightSession.ts` | 注释明确移植自 WebFetcher | 高 | 禁止移植 |
| `src/ui/emoji.js` | DyHub | 头部称参考 `skmcj/dycast`；上游无 LICENSE | 中高 | 不复制映射表；本阶段无 GUI |
| `jsScript/webmssdk.js` | Go `douyinLive` | 文件头称从平台 `webmssdk.es5.js` 抽取修改 | 高 | 禁止复制 |
| `internal/webcastsign/native.go`、`sign/ab_sign.go` | Go `douyinLive` | 注释/测试显示插桩、差分与逆向 | 高 | 不移植 |
| `lib/sign.js` | TS `dy-comment-cast` | 平台混淆代码；仓库无根许可证 | 高 | 禁止复制 |
| vendor `sign.js`/`a_bogus.js`/proto | Toolkit | AGPL 仓；`NOTICE.md` 指向 WebFetcher | 高 | 不复制 |
| `.env.example` 非占位 Key | Java 仓库 | 59 字符疑似 RapidAPI Key | 安全高 | 不复述、不使用；提醒上游撤销轮换 |
| 完整 `douyin.proto` | 多个参考仓 | 来源与修改历史混杂，字段存在冲突 | 中高 | 不整文件复制；按协议事实独立维护最小 schema |

## 5. 新 SDK 当前资产

| 资产 | 声明/状态 | 发布前动作 |
|---|---|---|
| Workspace Rust 源码 | Cargo 声明 `license = "MIT"`，根目录已添加 `LICENSE` | 发布前确认版权主体与 NOTICE 需要 |
| `douyin-live-proto` 手写 schema/解码 | 独立编写，无外部文件整段复制 | 保留设计来源记录；新增 schema 变更需审计来源 |
| 签名模块 | `SigningProvider`、Rust 原生 WebSocket 签名、Noop/Static/HTTP Provider | 原生实现依据公开协议行为独立重写，未复制参考仓库源码、AGPL 资产或混淆脚本；平台更新与发布前法务复核仍需持续 |
| 测试 fixture | 当前仅合成构造帧/模拟服务端 | 明确标 `synthetic`；真实脱敏样本需授权与来源记录 |
| Rust 依赖 | `Cargo.lock` 共 231 个注册表包；初步元数据扫描均为宽松许可证组合，无强制 AGPL/GPL | 发布前生成 SBOM、检查实际 `LICENSE*`/NOTICE；禁止新增 AGPL/来源不明依赖 |
| `docs/research` 引用 | 仅事实摘录与链接，未复制大段参考源码 | 保留固定 SHA、链接与审计日期 |

## 6. 依赖与供应链要求

1. `Cargo.lock` 必须提交并固定解析结果。
2. CI 应生成第三方依赖许可证清单（例如 `cargo metadata`/`cargo deny`），并对未知许可证人工复核。
3. 禁止把参考仓库源码 vendor 到 SDK，除非单独完成许可证兼容、NOTICE 与来源审计。
4. 发布包不得包含 Cookie、Bearer Token、真实签名 URL、授权直播间原始帧或含个人信息的事件日志。
5. 真实 fixture 应保存在受控位置或经授权后脱敏入库；每个样本记录采集日期、授权依据、脱敏步骤和 SHA-256。
6. 参考仓库 issue、README 与作者观察只作为证据线索，不构成平台授权或技术保证。

## 7. 对外声明建议

README/发布说明应表述为：

> 本项目为独立 Rust 实现，参考公开仓库的协议行为与兼容契约，但未复制或分发其签名脚本、逆向算法或来源不明的 schema/UI 资产。当前提供 Rust 原生 WebSocket 签名和可替换 Provider，但平台更新可能使原生签名失效，发布前仍需进行法务与协议兼容复核。

在取得授权实机验证前，不得使用“已兼容当前抖音线上协议”“已验证生产可用”等措辞。

