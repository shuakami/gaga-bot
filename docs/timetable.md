# 课表 JSON

从[嘎嘎课程表](https://github.com/shuakami/timetable)导出后，可以直接[导入机器人](guide.md#导入课表)。[完整示例](../demo/timetable.json)包含课程、考试、军训和调休数据。

`startDate` 填开学日期，`totalWeeks` 填学期周数（1 到 60）。`timeSlots` 定义各节课的起止时间，`courses` 引用对应节次。下面是前两周周一第一节的高等数学。

```json
{
  "tableName": "示例班级课表",
  "startDate": "2026-09-07",
  "totalWeeks": 16,
  "timeSlots": [{ "node": 1, "startTime": "08:00", "endTime": "08:40" }],
  "courses": [
    { "name": "高等数学A", "day": 1, "startNode": 1, "step": 1, "weeks": [1, 2],
      "teacher": "陈明", "location": "东校区 1#A101" }
  ],
  "events": [],
  "extras": [],
  "cancels": [],
  "swaps": []
}
```

- `courses`：`day` 1–7 表示周一到周日，`step` 是连堂节数，`weeks` 是上课周次。
- `events`：跨天事件 `{name, start, end}`；军训可带 `unit`（营连）、`routine`（作息）、`schedule`（逐日时段块）；校运会写 `kind: "sports"`。
- `extras`：一次性加课或考试。考试加 `invigilators`（或 `examTeacher`）与 `note`，`location` 即考场；线上考试写 `online: true`、`platform`、`courseId`、`span`。
- `cancels`：`[{ date, node }]`，按实际日期停掉对应节次，不影响临时加课。
- `swaps`：`[{ date, as }]`，`date` 这天按 `as` 那天的课表上课（调休补课，假期也照推）。

