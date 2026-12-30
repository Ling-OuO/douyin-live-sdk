# opedium/douyin-live-proto 协议参考审计

> 固定提交：`d3b2d9c05513e3a34096c28f1213a171ce882b5e`（`master`）  
> 审计日期：2026-12-29  
> 用途：一级 Wire method 名称和字段参考，不作为运行时依赖

## 结论

- 仓库 README 声明 MIT，协议定义文件为 `douyin_live.proto`，字段手册为 `docs/complete_payload_reference.md`。
- 字段手册的 Wire 名称映射表列出 82 个一级业务 method。SDK 将这 82 个名字冻结在 `douyin_live_proto::REFERENCE_METHODS`，并有测试保证数量和唯一性。
- SDK 只按独立手写 schema 解码已经有稳定字段证据的消息。其余参考 method 输出 `RawEvent::KnownOpaque`，只保留有界顶层 wire 字段摘要，不复制完整 proto 文件，也不把不确定字段解释成业务语义。
- 参考仓库的 `sampled_payload` 是公开的脱敏样本索引。当前 SDK 没有把其中样本当作本次真实直播采集结果，也没有把原始样本复制到生产输出。

## 当前差集

已结构化的一级消息包括 Chat、EmojiChat、Fansclub、Control、Member、Banner、RoomStats、RoomUserSeq、RanklistHourEntrance、RoomRank、Like、Social、Gift、GiftSort、RoomDataSync、LowPcuGuide、LowPcuGuideChat、ResidentGuest 和 RoomCommentTopic。参考清单中其余 64 个 method 均被识别为 `known_opaque`。清单外的新 method 仍输出 `unknown`。

## 合规边界

本审计只吸收名称、字段编号和协议行为事实。没有复制签名脚本、平台混淆代码或完整第三方 schema 文件。若未来把某个 `known_opaque` method 提升为 typed 事件，必须记录字段来源、wire 样本、许可证和回归测试。
