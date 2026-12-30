# 直播间动态事件

使用 `watch` 时，每行是一个事件。按 `kind.type` 分流，其他字段从同一个 `kind` 对象读取。只把 `chat` 交给 `NormalizedDanmaku::from_event`。用户进场提示、榜单文案和横幅里也可能出现点歌关键词。

| 抖音 method | kind.type | 常用字段 |
|---|---|---|
| `WebcastMemberMessage` | `member` | `user.nickname`、`user.fansClub`、`member_count`、`enter_type`、`action`、`action_description` |
| `WebcastInRoomBannerMessage` | `banner` | `banner_format`、`banner_data`、`position`、`action_type`、`container_type`、`op_type` |
| `WebcastRoomStatsMessage` | `room_stats` | `display_short`、`display_middle`、`display_long`、`display_value`、`total`、`display_version`、`incremental`、`is_hidden`、`display_type` |
| `WebcastRanklistHourEntranceMessage` | `ranklist_hour_entrance` | 每组的 `details[].title`、`ranklist_type` 和 `pages[].content` |
| `WebcastRoomUserSeqMessage` | `room_user_seq` | `total`、`total_user`、`online_user_for_anchor` |
| `WebcastRoomRankMessage` | `room_rank` | `ranks[].score_str`、`profile_hidden` 和允许展示时的 `user` |
| `WebcastLikeMessage` | `like` | `count`、`total`、`user`、`scene` |
| `WebcastSocialMessage` | `social` | `action`、`share_type`、`share_target`、`follow_count`、`user` |
| `WebcastGiftMessage` | `gift` | `gift_id`、`user`、`gift.name`、`gift.diamond_count`、数量/组数/连击字段 |
| `WebcastGiftSortMessage` | `gift_sort` | `sort_type`、`scene` |
| `WebcastRoomDataSyncMessage` | `room_data_sync` | `room_id`、`sync_key`、`version`、有界 payload 摘要 |
| `WebcastLowPcuGuideMessage` | `low_pcu_guide` | 有界 guide payload 摘要 |
| `WebcastLowPcuGuideChatMessage` | `low_pcu_guide_chat` | 有界 chat payload 摘要 |
| `WebcastResidentGuestMessage` | `resident_guest` | `resident_count` |
| `WebcastRoomCommentTopicMessage` | `room_comment_topic` | `count`、话题和精选评论 payload 摘要 |

参考协议中另外 64 个一级 Wire method 也已被 SDK 识别。它们输出 `kind.type = "known_opaque"`，保留 `method`、`payload_len` 以及有界的顶层 protobuf 字段摘要（字段号、wire type、长度、varint 值和短文本摘要）。这包括 PK、连麦、抽奖、福袋、装修、礼物效果、系统通知等类型。字段语义尚未有足够稳定的跨版本证据时，不把二进制字段猜成业务字段。真正不在参考清单中的新 method 才输出 `unknown`。

## 快速查看

在 SDK 工作区内执行以下离线命令，查看八种事件的合成示例。无需直播间、凭据或网络连接。

```powershell
.\target\release\douyin-live-cli.exe decode-frame .\fixtures\synthetic\proto_v1\response_room_events_gzip.bin |
  ConvertFrom-Json | ForEach-Object { $_.messages.event } | ConvertTo-Json -Depth 20
```

`decode-frame` 展示协议层 `messages[].event.kind`，其中用户粉丝团字段名是 `user.fans_club`。`watch` 展示 SDK 标准化事件，用户字段使用 `user.fansClub`。以下摘录只展示四个合成事件在 `watch` 的部分字段，省略了事件信封和次要字段。

```json
[
  {"type":"member","user":{"nickname":"合成测试用户","fansClub":{"name":"合成粉丝团","level":8}},"member_count":42,"enter_type":1,"action":2},
  {"type":"banner","banner_format":"json","position":3,"banner_data":{"title":"合成横幅"}},
  {"type":"room_stats","display_long":"42人在线","display_value":42,"total":123,"is_hidden":false},
  {"type":"ranklist_hour_entrance","global_infos":[{"details":[{"title":"合成小时榜","pages":[{"content":"第1页"},{"content":"第2页"}]}]}]}
]
```

## 读取规则

- **成员**。昵称保留服务端提供的字符串。粉丝灯牌可能缺失或只有等级，不能据此补造名称。嵌套用户 ID 优先取 `id_str`，缺少有效 ID 时可回退到成员消息的 `user_id`。这两个 ID 均以字符串输出。动作与进入类型保留原值，成员消息不一定表示进场。
- **横幅**。tag 2 最多展开 64 KiB。可解析的 JSON 直接放入 `banner_data`，普通 UTF-8 文本保持字符串。用 `banner_format` 区分 `json`、`text`、`missing`、`binary` 和 `oversized`。后三者输出 `null` 并保留长度及可用元数据。横幅内容可能含参与者信息和调试字段，转发或落盘前应筛选。SDK 不访问横幅中的链接，也不执行其中的内容。
- **统计**。缺失字段不输出，明确传入的 0 和 false 保留。`display_value`、`total`、`total_user` 分别读取，不能互相代填，也不能据此判断下播。
- **榜单**。小时榜入口分别遍历 `global_infos`、`default_global_infos`、`vertical_infos`、`default_vertical_infos`。每组可有多个详情，每个详情可有多页。页面保留内容、颜色、次数与内容类型。房间榜单独输出，若条目设置 `profile_hidden=true`，协议层和标准化事件均省略该条目的用户信息。
- **贡献榜**。`room_user_seq` 还可以包含 `ranks_list` 和 `seats_list`。每个贡献者保留分数、排名、增量、隐藏标记、分数描述和用户信息。当前真实窗口已观察到贡献者列表，但没有把它当作小时榜入口的字段。
- **礼物**。`gift` 事件保留送礼用户、收礼用户、礼物 ID、礼物名称、钻石数、粉丝票/组数/连击数量、总数和结束标记。礼物字段在不同协议版本中有字符串和数值两种 wire 表现，SDK 对数量做兼容解码并统一成字符串。
- **同步和引导**。`room_data_sync`、`low_pcu_guide` 和 `low_pcu_guide_chat` 的 opaque payload 最多展开 64 KiB。JSON 解析为对象，普通 UTF-8 保持文本，二进制只报告 `len` 和 `binary`，不替换成乱码。它们不会进入点歌路由。
- **异常**。SDK 对需要确认的 Response 先 ACK，再逐条解码。参考清单内方法的损坏载荷产生 `protocol_error`，参考清单外的新方法产生 `unknown` 并带上方法名和长度。尚未建立稳定字段映射的参考方法产生 `known_opaque`，不会吞掉同一 Response 中的其他消息。额外的未建模 protobuf 字段由 prost 跳过。离线命令将损坏消息列入 `messageErrors`。
- **指标**。会话报告的 `members`、`banners`、`roomStats`、`roomUserSeq`、`ranklistHourEntrances`、`roomRanks`、`likes`、`social` 按解码并通过去重的事件计数。队列丢弃另计。`--max-events` 限制 stdout 行数，包含连接状态，末帧已经解码的消息可能超出输出上限。

[字段来源](./protocol-matrix.md#9-消息与字段) · [真实环境验证](./real-world-verification.md) · [离线回归](./test-report.md)
