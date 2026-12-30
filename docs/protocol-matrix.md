# 抖音直播弹幕协议差异矩阵

> 状态：Phase 0 协议调研基线  
> 日期：2026-12-29  
> Phase 0 基线依据固定提交源码、公开 issue 与作者文档。2026-12-29 在两个授权房间完成短时直连，仅保留聚合观测，未保存真实帧。

> 首次直连收到 33 帧、26 条消息，发送 8 次 binary 心跳与 25 次 ACK。随后原生签名会话观测到下播 status=3。房间事件的验证窗口见[真实环境验证](./real-world-verification.md)。WebSocket PING 心跳、ACK header 变体和长期游标恢复仍待实测。

## 1. 阅读方式

本文把证据分为四级：

- **E1 源码确认**：固定提交中可直接核对字段编号或算法分支。
- **E2 多实现一致**：至少两个独立实现一致，但仍缺真实帧闭环。
- **E3 冲突/待验证**：实现、schema 或作者观察互相冲突。
- **E4 无证据**：没有公开源码或本次未获得授权样本。

“Rust 基线”表示当前工程为避免猜测而选择的保守行为，不等于平台最终规范。

## 2. 固定来源

| 简称 | 仓库与 Commit | 证据文件/报告 |
|---|---|---|
| JunLive | `xinyuzjj/junlive@4ebe16d` | `danmaku/douyin.rs`、`danmaku/sign.rs`；[审计报告](research/audit-junlive-webfetcher.md) |
| WebFetcher | `saermart/DouyinLiveWebFetcher@40a904b` | `liveMan.py`、`protobuf/douyin.proto`；[审计报告](research/audit-junlive-webfetcher.md) |
| DyHub | `ymstar/dyhub@441276b` | `lightweightSession.ts`、`douyin.proto.ts`、`normalizer.ts`；[审计报告](research/audit-dyhub.md) |
| Go | `jwwsjlm/douyinLive@c79f2ee` | `message_decode.go`、`heartbeat.go`、`room_info.go`；[审计报告](research/audit-other-repos.md) |
| TS | `adseng/dy-comment-cast@31c89a7` | `src/danmaku.ts`、`src/message-parser.ts`；[审计报告](research/audit-other-repos.md) |
| Toolkit | `chuanyue98/douyin-live-toolkit@4b4b7c1` | `ws_client.py`、`dispatcher.py`、`room.py`；[审计报告](research/audit-other-repos.md) |
| Java | `lulajax/DouyinLiveJava@b812242` | `DouyinWebSocketClient.java`、`MessageRouter.java`；[审计报告](research/audit-other-repos.md) |
| Proto reference | `opedium/douyin-live-proto@d3b2d9c` | `docs/complete_payload_reference.md`、`douyin_live.proto`；仅提取 82 个 Wire method 名称与字段事实 |

## 3. 核心帧结构

### 3.1 `PushFrame`

| 字段 | 编号 | 类型 | 证据 | 说明 |
|---|---:|---|---|---|
| `seqId` | 1 | uint64 | E1 | 序列号 |
| `logId` | 2 | uint64 | E1 | ACK 必须回显的原帧 ID |
| `service` | 3 | uint64 | E1 | 服务标识 |
| `method` | 4 | uint64 | E1 | 帧级 method |
| `headersList` | 5 | repeated Header | E1 | 含 `compress_type`、可能的 `im-internal_ext` |
| `payloadEncoding` | 6 | string | E1 | 编码描述 |
| `payloadType` | 7 | string | E1 | `hb`、`ack`、`msg`/`push` 或未知 |
| `payload` | 8 | bytes | E1 | 压缩或明文业务载荷 |

### 3.2 `Response`

| 字段 | 编号 | 类型 | 证据 | Rust 基线 |
|---|---:|---|---|---|
| `messagesList` | 1 | repeated Message | E1 | 保留并逐条分发 |
| `cursor` | 2 | string | E1 | 更新重连 cursor |
| `fetchInterval` | 3 | uint64 | E1 | 保留 |
| `now` | 4 | uint64 | E1 | 保留 |
| `internalExt` | 5 | string | E1 | 更新重连上下文；ACK 基线载荷 |
| `fetchType` | 6 | uint32 | E1 | 保留 |
| `routeParams` | 7 | map | E1 | 保留 |
| `heartbeatDuration` | 8 | uint64 | E1 | 保留；是否动态生效待验证 |
| `needAck` | 9 | bool | E1 | ACK 门控 |
| `pushServer` | 10 | string | E1 | 动态端点候选；当前连接循环尚未切换 |
| `liveCursor` | 11 | string | E1 | 保留 |
| `historyNoMore` | 12 | bool | E1 | 保留 |

### 3.3 `Message`

| 字段 | 编号 | 类型 | Rust 基线 |
|---|---:|---|---|
| `method` | 1 | string | 已知 method 路由；未知 method 保留 |
| `payload` | 2 | bytes | 按 method 解码 |
| `msgId` | 3 | int64 | 去重优先键之一 |
| `msgType` | 4 | int32 | 保留 |
| `offset` | 5 | int64 | 保留 |
| `needWrdsStore` | 6 | bool | 保留 |
| `wrdsVersion` | 7 | int64 | 保留 |
| `wrdsSubKey` | 8 | string | 保留 |

## 4. 跨实现能力矩阵

| 能力 | JunLive | WebFetcher | DyHub lightweight | Go | TS | Toolkit | Java | 证据 |
|---|---|---|---|---|---|---|---|---|
| 房间查询 | `web/enter` | HTML 正则 + `web/enter` | HTML 正则 | `web/enter` + 页面/状态 API | 页面 + `web/enter` | HTML + `web/enter` | 外部 Provider | E1 |
| `web_rid`/`room_id` | 部分混用 | 区分但正则脆弱 | 区分后统一对外 `web_rid` | 显式区分 | 区分 | 区分 | Provider 接受两种输入 | E1 |
| HTTP 签名 | 原生 `a_bogus` | `a_bogus` + `__ac_signature` | `acSignature` + `a_bogus` | 原生 `a_bogus` | 部分参数 | `a_bogus` + `__ac_signature` | 外部服务 | E1；有效性与授权 E4 |
| WS 签名 | QuickJS + `sign.js` | MiniRacer + `sign.js` | Node VM + `sign.js` | Rust 原生 / 外部 Provider | Node VM + `sign.js` | MiniRacer + `sign.js` | 外部 `/sign` | E1；原生短测已通过，长期有效性仍属 E4 |
| WS 入口 | 5 个固定 host | 单固定 host | 单固定 host | `/im/fetch` 后动态 `pushServer` | 单固定 host | 单固定 host | Provider 返回 URL | E1 |
| 心跳 | WS PING 携带 `hb` | WS PING 携带 `hb` | binary `hb`，5s | binary `hb`，协商/最低 10s | binary `hb`，5s | WS PING 携带 `hb` | binary `hb`，Provider 间隔/10s | **E3**；Rust binary 路径短测通过 |
| ACK 门控 | 无 ACK | `need_ack` | `needAck` | header 分支未再查 `NeedAck` | `needAck` | `need_ack` | `needAck` | E1；分支差异 E3 |
| ACK 载荷 | 无 | `Response.internal_ext` | `Response.internalExt` | header 优先、回退 Response | Response | Response | Response | **E3**；Rust Response 路径短测通过 |
| gzip 错误 | 回退原始 payload | 抛异常 | 吞错返回空 | 显式错误 + 限额 | 日志后丢 | 无上限 | 失败回原始 payload | E1 |
| 自动重连 | 固定 3s | 无 | 生命周期分支 + 指数退避 | 指数退避 + jitter + 次数上限 | 固定 3s 无限 | 固定 5s 可配 | 无 | E1 |
| 去重 | 无 | 无 | 20 万 FIFO `msgId` | 未统一 | 无 | 有限采样/存储 | 礼物 combo 聚合 | E1 |
| 有界背压 | 无 | 无 | 无 | 有界读/写超时，未见事件队列策略 | 无 | 无明确队列 | 无 | E1 |
| 下播判断 | 无 | `Control.status=3` | 状态解析 + Control | `Control.action=3` + 状态双确认 | 只打印 | `Control.status=3` 停连 | 只发事件 | **E3** |
| FansClub | 仅 Chat user | User.fansClub | 映射 name/level/status/anchorId | 原始事件为主 | 仅消息文本 | 用户画像 + 默认值归一 | proto 有但未映射到 User | E1/E2 |
| 未知 method | 忽略 | 异常后吞掉 | 转 `unknown` | 可订阅原始消息 | 打印 | 计数 + 限量原始转储 | `onUnknown` | E1 |

## 5. 房间解析与直播状态

### 5.1 已确认字段路径

结构化 `web/enter` 响应中，公开实现主要读取：

- `data.data[0].id_str`：内部 `room_id`
- `data.data[0].status`：房间状态候选
- `data.user.id_str`：主播 UID
- `data.user.nickname`：主播昵称
- `data.data[0].title`：标题

部分实现还读取顶层 `data.room_status`。由于字段语义冲突，Rust 解析器保留该值但不据此做 `Live/Ended` 判定。

### 5.2 冲突记录

| 来源 | 声明 |
|---|---|
| JunLive | `room.status == 2` 判定直播中 |
| DyHub 源码注释 | `status == 2` 为直播中、`4` 为已结束；其他值未验证 |
| WebFetcher 注释 | `room_status: 2` 已结束、`0` 直播中 |
| Toolkit README | 作者观察 `web/enter.status == 2` 直播、`3` 已下播；0/1/4/5 未枚举 |
| Go | `status == 2` 视为直播；独立状态 API 区分 online/offline/account_no_room/unknown/not_found |

结论：字段名、路径与枚举值均未形成跨来源一致证据。Rust 当前只确认 `room.status: 2=Live, 4=Ended`，其他值（包括顶层 `room_status`）保持 `Unknown`，不得用观看人数 `0` 推断离线。

### 5.3 下播控制消息

WebFetcher、DyHub、TS、Toolkit 的 schema 把字段 2 命名为 `status`，并观察到 `status == 3` 表示结束；Go 依赖把同编号字段命名为 `action`，同样用值 3 表示离线。

这是“字段编号与值一致、字段名不同”的典型 schema 漂移。Rust 当前使用 `status` 命名，收到值 3 进入 `Ended`。仍需真实 `WebcastControlMessage` 原始字节确认字段编号、值及是否要求状态查询二次确认。

## 6. 心跳

### 6.1 三种候选

1. **应用层 binary `hb`**：发送 `PushFrame{payload_type="hb"}` 的二进制 WS 消息。DyHub、Go、TS、Java 采用。
2. **WS PING opcode 携带 protobuf**：JunLive、WebFetcher、Toolkit 采用。
3. **标准 WS PING 空载荷/Pong 保活**：可与前两者共存，但不等于业务层心跳。

### 6.2 间隔

- 固定 5 秒：多个参考实现。
- 握手 `ping-interval` / `Response.heartbeat_duration`：Go 支持并设置安全下限。
- Java Provider：可下发 `intervalMs`，缺省 10 秒。
- Rust：默认 binary `hb`、10 秒、可配置；授权房间短测中 5 秒间隔的 binary 心跳被使用且会话继续接收帧；保留 `WebSocketPing` 模式；`heartbeat_duration` 动态覆盖仍未验证。

## 7. ACK

### 7.1 跨实现一致部分

- 原始帧带 `PushFrame.log_id`。
- `Response.need_ack` 为 ACK 门控。
- 响应发送二进制 `PushFrame`，`payload_type = "ack"`。
- `payload` 至少包含 UTF-8 编码的 `Response.internal_ext`。

### 7.2 冲突部分

Go 实现报告抓包中 `PushFrame.headers["im-internal_ext"]` 与 `Response.internal_ext` 的 `first_req_ms/seq` 存在系统性差异，因此优先回显 header；但该分支未再次检查 `NeedAck`。其余四仓主要回显 `Response.internal_ext`。

在取得同一帧原始 header、Response 与抓包时序前，Rust 保持：

```text
if response.need_ack:
    send PushFrame(log_id=frame.log_id, payload_type="ack",
                   payload=response.internal_ext.as_bytes())
```

后续应添加“header 与 Response 不同”“仅 header 存在”“need_ack=false 但 header 存在”三类 fixture。

## 8. gzip、尺寸与错误分类

### 8.1 参考差异

- JunLive：gzip 失败后回退原始 payload。
- WebFetcher：强制 `gzip.decompress`，异常向上冒泡，但无显式尺寸上限。
- DyHub：错误被捕获并返回空消息。
- Go：按 header 区分明文/gzip，显式错误，帧 16 MiB / 解压 32 MiB 上限。
- TS：强制 gunzip，无上限。
- Toolkit：强制 gunzip，无上限。
- Java：魔数判断；解压异常后回退原始压缩字节，无上限。

### 8.2 Rust 基线

| 条件 | 结果 |
|---|---|
| 原始帧 > 2 MiB | `FrameTooLarge`，解码前拒绝 |
| header `compress_type=gzip` 或 gzip magic | 限额解压，上限 8 MiB |
| header 指定未知压缩 | `UnsupportedCompression` |
| gzip 截断/损坏 | `InvalidGzip`，不回退 |
| 解压后超限 | `DecompressedTooLarge` |
| `PushFrame` 无法解码 | `FrameDecode` |
| `Response` 无法解码 | `ResponseDecode` |
| 已知 method 的 payload 损坏 | `MessageDecode { method, reason }` |
| 参考清单内但尚未 typed 的 method | `RawEvent::KnownOpaque { method, payload_len, fields }`，字段摘要有界且不推断语义 |
| 参考清单外的新 method | `RawEvent::Unknown { method, payload_len }` |

上限是本地安全策略而非平台协议常量，应可配置并记录在运行报告中。

## 9. 消息与字段

### 9.1 当前已知 method

| method | 关键字段 | 标准化结果 |
|---|---|---|
| `WebcastChatMessage` | user、content、eventTime、rtfContent | Chat |
| `WebcastEmojiChatMessage` | user、emojiId、emojiContent/defaultContent | Chat(sticker=true) 或 EmojiChat 原始 |
| `WebcastFansclubMessage` | user、type、content | FansClub |
| `WebcastControlMessage` | status | LiveStatus/Ended 或诊断 |
| `WebcastMemberMessage` | 2 用户、3 成员数、5–8 标记与排行、9 进入类型、10 动作、11 描述、12 用户 ID、14 提示、18 展示文本 | `member` |
| `WebcastInRoomBannerMessage` | 2 数据、3 位置、4 动作、5–6 容器地址、7 容器类型、8 操作 | `banner` |
| `WebcastRoomStatsMessage` | 2–4 展示文本、5 展示值、6 版本、7 增量标记、8 隐藏标记、9 total、10 展示类型 | `room_stats` |
| `WebcastRanklistHourEntranceMessage` | 2 入口 → 1–4 四组榜单 → 1 详情 → 1 页面、2 类型、3 标题、4–7 附加信息及链接 | `ranklist_hour_entrance` |
| `WebcastRoomUserSeqMessage` | 3 total、7 totalUser、10 onlineUserForAnchor | `room_user_seq` |
| `WebcastRoomRankMessage` | 2 榜单条目 → 1 用户、2 分数字符串、3 隐藏标记 | `room_rank` |
| `WebcastLikeMessage` | 2 本次计数、3 总计、5 用户、10 场景 | `like` |
| `WebcastSocialMessage` | 2 用户、3 分享类型、4 动作、5 分享目标、6 关注计数 | `social` |
| `WebcastGiftMessage` | 2 礼物 ID、3–6 数量、7/8 用户、9 重复结束、11 组 ID、15 礼物结构、16 日志 ID、25/29 显示与总数 | `gift` |
| `WebcastGiftSortMessage` | 2 排序类型、4 展示场景 | `gift_sort` |
| `WebcastRoomDataSyncMessage` | 2 房间 ID、3 同步键、4 版本、5 payload、6 业务日志 ID | `room_data_sync` |
| `WebcastLowPcuGuideMessage` | 2 guide payload | `low_pcu_guide` |
| `WebcastLowPcuGuideChatMessage` | 2 chat payload | `low_pcu_guide_chat` |
| `WebcastResidentGuestMessage` | 2 常驻访客数 | `resident_guest` |
| `WebcastRoomCommentTopicMessage` | 2 话题数据、3 评论数、4 精选评论数据 | `room_comment_topic` |
| 参考清单内未建模消息 | method、payload 长度、顶层字段摘要 | KnownOpaque，不中断连接 |
| 参考清单外消息 | method、payload 长度 | Unknown，不中断连接 |

字段编号参考 [WebFetcher 固定版本](https://github.com/saermart/DouyinLiveWebFetcher/blob/40a904bdb0561a5a9c958a95634a29681cc4fbf4/douyin.proto) 与本地固定的 DouyinLiveJava 协议定义。按 wire tag 独立实现 Rust 字段子集。横幅第二字段可对应上游的 extra 或 banner_data，第三字段沿用 position 命名。动作和类型保留数值，不推断每个枚举的业务含义。小时榜详情中的页面字段依次为内容、背景色、显示次数和内容类型。实测只验证收到的字段组合。

各类型的输出、缺省规则、隐私限制与示例见[房间事件接口](./room-events.md)。未知 method 保留名称和长度，已知消息中未建模的扩展字段由 prost 跳过。礼物和房间同步对字符串/数值 wire 差异采用有限 fallback，仍以真实窗口字段为准。

### 9.2 用户与粉丝团

已确认字段：

- `User.id` tag 1、`shortId` tag 2、`nickName` tag 3
- `User.avatarThumb` tag 9、`badgeImageList` tag 21、`payGrade` tag 23
- `User.fansClub` tag 24、`secUid` tag 46、`idStr` tag 1028
- `FansClub.data` tag 1
- `FansClubData.clubName` tag 1、`level` tag 2、`userFansClubStatus` tag 3、`badge` tag 4、`availableGiftIds` tag 5、`anchorId` tag 6

64 位 ID 对外使用十进制字符串，避免 JavaScript 精度损失。`idStr` 非空时优先于数值 `id`；`secUid` 空字符串映射为缺失；粉丝团全零默认值映射为缺失。

`FansclubMessage.type` 的公开注释仅列出升级=1、加入=2，但 issue 报告出现过 `type=6`。因此 Rust 保留原始整数，不把 1/2 当作完整枚举，未知值进入稳定事件并保留诊断计数。

### 9.3 时间

`eventTime` 在不同样本中可能为秒或毫秒。当前标准化规则：

- `0` → 缺失；
- `< 10^12` → 视为秒并乘 1000；
- `>= 10^12` → 视为毫秒。

该阈值需要真实样本覆盖边界与异常值；异常时间不得静默覆盖接收时间。

## 10. 未知消息、异常与重连

| 情况 | 期望行为 | 当前基线 |
|---|---|---|
| 未知 payloadType | 保留类型和长度，不崩 | `DecodedFrame::Unknown` |
| 未知 method | 保留 method/长度，不中断 | `RawEvent::Unknown` |
| 已知 method 损坏 | 产生协议错误，不冒充未知消息 | `ProtocolError` + `ProtocolError` 事件 |
| gzip/Response 损坏 | 计数并记录，不把坏帧当空成功 | 拒绝帧并记录警告 |
| 服务端关闭/网络错误 | 按退避重连并重新签名 | 支持 |
| 空闲超时 | 视为异常断开 | 支持 |
| 显式停止 | 进入 `Stopped`，不重连 | 支持 |
| `Control.status=3` | 进入 `Ended`，不重连 | 支持，语义待实机复核 |

参考实现中的重连差异从“无重连”到固定 3/5 秒，再到指数退避与 jitter 不等。Rust 选择有界配置、稳定窗口、端点轮换与每次重签；真实服务端 close code 的可恢复分类仍需样本。

## 11. 未决协议问题与所需证据

| 编号 | 未决问题 | 所需证据 | 当前处理 |
|---|---|---|---|
| P-01 | 当前 WS 签名是否有效 | 授权房间、合法 Provider、握手成功原始日志 | 2026-12-29 单房短测成功；不承诺长期有效 |
| P-02 | binary `hb` 与 WS PING 载荷哪个被接受 | 授权抓包 + 服务端响应 | binary 单房短测通过；WS PING 仍待验证 |
| P-03 | `heartbeat_duration` 单位与覆盖规则 | 不同值的真实 Response | 解码保留，配置优先 |
| P-04 | ACK header 与 `internal_ext` 哪个正确 | 同一帧 header/Response + 服务端确认 | 使用 Response.internal_ext；单房短测发送后连接持续，header 对照待验证 |
| P-05 | `room.status`/`room_status` 完整枚举 | 开播、下播、未开播、封禁、回放样本 | 仅 2/4 映射，其余 Unknown |
| P-06 | `ControlMessage` tag 2 是否始终为结束状态 | 原始字节与前后房间状态 | tag 2=status，值 3=Ended |
| P-07 | FansClub 未知 type 与全零默认值 | 真实粉丝团消息序列 | 保留原始值，零值转缺失 |
| P-08 | 匿名/登录态能力差异 | 同房间两种授权态对照 | 文档化能力，不承诺全量 |
| P-09 | 大流量补拉与游标语义 | 受控高负载房间与重复/缺口统计 | 保留 cursor/internal_ext，背压可观测 |

当前矩阵证明“Rust 实现与公开源码/设计一致”，并有一组 2026-12-29 单房短测支持 binary 心跳与 Response ACK 路径；它仍不构成全量未来兼容性承诺。

