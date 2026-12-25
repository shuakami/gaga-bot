# JSON 指令参考

每次单聊发送一个 JSON 对象。下方的 `{...}` 代表[完整课表](timetable.md)，`id` 用机器人回复的编号替换。`group` 可以填绑定序号（`/status` 里能看到）或群 openid；只绑定了一个群时可省略。

```text
{"cmd":"groups"}
{"cmd":"set_timetable","group":1,"table":{...}}
{"cmd":"set_timetable","group":1,"url":"https://example.com/table.json"}
{"cmd":"preview","group":1,"date":"2026-10-15","mode":"day"}
{"cmd":"preview","group":1,"mode":"next","time":"08:40"}
{"cmd":"change","group":1,"table":{...}}
{"cmd":"add_event","group":1,"name":"军训","start":"2026-09-01","end":"2026-09-13"}
{"cmd":"remove_event","group":1,"name":"军训"}
{"cmd":"add_swap","group":1,"date":"2026-09-20","as":"2026-09-22"}
{"cmd":"remove_swap","group":1,"date":"2026-09-20"}
{"cmd":"add_class","group":1,"date":"2026-09-22","name":"高数","node":3,"step":2,"teacher":"陈明","location":"2#603"}
{"cmd":"remove_class","group":1,"date":"2026-09-22","name":"高数"}
{"cmd":"notice","group":1,"text":"明天下午 2:30 全体到大礼堂开班会"}
{"cmd":"settings","group":1,"morning":"07:00","evening":"21:30","weekly":"SUN 20:00","lead_first":30,"lead":15,"enabled":true}
{"cmd":"status","group":1}
{"cmd":"status","group":1,"mode":"debug","days":7}
{"cmd":"confirm","id":"c_8f3a"}
{"cmd":"cancel","id":"c_8f3a"}
```

- `table` 与导出的课表 JSON 相同（`startDate` `totalWeeks` `timeSlots` `courses`）。`cancels: [{date, node}]` 表示实际日期当天停掉对应节的常规课，不影响临时加课，也不随调休日期变化。
- `add_swap`：补课，`date` 这天上 `as` 那天的课（按 `as` 的周次和星期取课），覆盖周末和法定假期；早报 / 晚报 / 周报 / 下节课都按这天推，图上标「周日（补周二课）」。存在 `swaps: [{date, as}]`；`change` 换课表时新 JSON 没写 `events` / `swaps` / `extras` / `cancels` 就沿用旧的。
- `add_class`：一次性加课，只在 `date` 这天从第 `node` 节起连上 `step` 节（默认 1），`teacher` / `location` 可选；与当天常规课并列，假期 / 事件期间也照推。同一天同名重发会覆盖；`remove_class` 不给 `name` 则清空当天所有临时课。存在 `extras: [{date, name, startNode, step, teacher?, location?}]`，`change` 时同样沿用。
- `status` 加 `mode:"debug"`：逐日列出接下来 `days` 天（默认 7，1–14）每一节课（时刻 / 节次 / 教室 / 是否临时加课）、当天特殊状态（补课 / 假期 / 事件 / 未开学），以及每一条推送（早报 / 晚报 / 周报 / 每节下节课含段首提前）的计划时刻、内容、补发窗口、会不会因无内容跳过，以及 `sent_log` 里的已发 / 跳过 / 失败记录；开头附课表元信息和 `events` / `swaps` / `extras` 原文。计算与真实调度同一套代码（渲染服务 `/schedule` + `next_fires`），回复超长会按行拆成多条。
- JSON 指令 `change` 先预览，确认时才替换课表。文字改课则[立即保存](guide.md#单聊指令)。`change` / `notice` 先回预览图，10 分钟内 `confirm` 才推群。`change` 对比从今天起 8 天内（含下周同一天）第一个有改动的日子；今天已上完的课改了不算，顺延到下一个有改动的日子。
- `preview` 的 `mode` 支持 `day`、`evening`、`week` 和 `next`。`next` 的 `time` 默认取当前时刻。
- `lead`：每节课开课前几分钟推「下节课」，默认 15，0 关闭，上限 120。
- `lead_first`：午休后 / 晚饭后第一节（与上节空档 ≥60 分钟）额外再提前几分钟推一张；早上第一节已有早报，不多推，默认 30（须大于 `lead` 才生效），0 关闭，上限 120。
- 写操作会重新核对当前群内身份；`super_admins` 不受限。

军训相关的 JSON 指令：`set_military`（写入军训事件，同名替换）、`military`（查看当前军训事件）、`remove_military`（移除）。字段与 `events` 里的军训事件一致。
