# 实时弹幕采集观察

> 2026-12-29，授权房间 `<web-room-id>`，直连，不使用局域网代理。首次窗口使用 `--native-signature` 和短期凭据，随后窗口使用自动首页 Cookie 获取。本文只保留聚合结果，不保留真实用户字段。

## 已观察到的 Chat 事件

标准化 NDJSON 的 `kind.type=chat` 已包含以下字段：

- `user.id`、`user.shortId`、`user.nickname`
- `user.avatar`、`user.secUid`、`user.payLevel`
- `user.fansClub.name`、`user.fansClub.level`、`user.fansClub.status`、`user.fansClub.anchorId`
- `content`、`eventTimeMs`

实测中采集事件里的昵称保留了中文、英文、特殊字符和扩展 Unicode 字符，没有被 SDK 截断。兼容旧点歌路由时，`DanmakuRouter` 仍按原项目契约将输出昵称限制为 40 个 UTF-16 code units，原始 Chat 事件本身保持完整。聊天正文保留原始文本和表情占位符，后续路由层可按原项目规则清理或识别关键词。

## 粉丝团字段注意事项

多条真实聊天都包含 `fansClub`。其中有些消息的 `name` 为空字符串，但 `level`、`status` 和 `anchorId` 仍然存在。当前 SDK 保留这些原始字段，不把空名称误判为没有粉丝团。点歌机后续应优先使用 `level` 和 `status`，并把 `name` 作为可选展示字段。

## 已结构化的房间动态

成员、横幅、房间统计、小时榜和贡献者列表已在后续窗口解码。一个约 81 秒的自动 ttwid 窗口收到 186 条成员、10 条 JSON 横幅、20 条房间统计、20 条 RoomUserSeq、1 条小时榜入口、3 条房间榜、1 条点赞和 4 条社交事件。随后约 52 秒窗口收到 125 条成员、8 条横幅、8 条房间统计、8 条 RoomUserSeq、1 条房间同步、1 条小时榜入口、1 条房间榜、2 条常驻访客、1 条低活跃引导和 1 条低活跃引导聊天。最新 release 短测收到 9 条带贡献者列表的 RoomUserSeq，房间同步已无协议错误。礼物和评论话题在这些窗口均未出现。以上是单次授权窗口的观测，不代表所有房间或未来协议版本。

## 参考协议中尚未标准化的 method

此前采集输出里曾被列为未标准化的消息现在已经完成分类：

- `WebcastRoomStreamAdaptationMessage`

它输出为 `known_opaque`，保留 method 名、payload 长度和字段摘要，会继续 ACK 和处理同一 Response 中的 Chat。`WebcastRoomCommentTopicMessage` 已有 typed 解码，但在本次授权窗口没有真实出现。真正不在参考清单中的新 method 才是 `unknown`，不会阻塞点歌机的聊天输入链路。低活跃引导和常驻访客已经结构化。

## 点歌机适配边界

采集层只负责完整接收和标准化 Chat。`NormalizedDanmaku::from_event` 会把原生 Chat 映射为 `Source::Native` 的下游输入，保留昵称、灯牌等级、正文和事件时间。`content` 直接交给下游命令解析器，现有路由层已经覆盖 `排队 X`、`排 X` 和 `排队 X 盲盒`，并保留去重、粉丝团阈值、队列上限和重复歌曲策略。采集进程当前不会自动修改歌单或业务状态机。

本观察文档不保存真实用户 ID、昵称、头像 URL、`sec_uid` 或原始协议帧。示例字段只描述结构，不把实时个人信息写入仓库。
