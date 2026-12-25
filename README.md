![嘎嘎课表机器人](docs/banner.png)

# 嘎嘎课表机器人

每天 07:00 的早报、21:30 的晚报、周日 20:00 的下周预告，再加上每节课开课前 15 分钟的「下节课」卡片——全部渲染成图片直接推到 QQ 群。管理员在单聊里说一句「明天英语停课」，机器人就把调课图发到群里，等你确认。

整套东西跑在自己的机器上：Rust 单文件可执行、本地 Playwright 出图、SQLite 存数据，没有云端服务。

[![license](https://img.shields.io/badge/license-GPL--3.0-blue.svg)](LICENSE)
![rust](https://img.shields.io/badge/Rust-2021-orange.svg)
![node](https://img.shields.io/badge/Node-%E2%89%A5%2020-3c873a.svg)
![platform](https://img.shields.io/badge/Windows%20%C2%B7%20Linux%20%C2%B7%20macOS-lightgrey.svg)

## 特性

- **四类定时推送**：早报、晚报、周报按下发时间自动出图；每节课开课前再推一张「下节课」，带建议闹钟、教室、课间多久、是否需要换教室。
- **一句话调课**：`/停课 明天 英语`、`/调课 10-16 创新创业 到 10-13 5 2#A203`、`/加课`、`/补课`、`/恢复`，机器人生成调课对比图（调走 / 不上 / 新增都单独标出来），确认后才推群；`/撤销` 可以退回上一版课表。
- **特殊日子也画得清楚**：军训日程与作息、校运会、期末考试（考场 / 监考 / 提醒）、线上考试（平台 / 课程号 / 截止日）、停课、调休补课。
- **不编造内容**：当天没有课、没有日程就不推（渲染直接返回 204）；错过的推送在窗口内补发；推送失败会私聊通知管理员。
- **数据留在本机**：课表、群绑定、推送记录都在本地 `gaga.db`；机器人密钥只从环境变量读。仓库里的示例课表和姓名全部是虚构的。

## 截图

![九种推送页面](docs/showcase.png)

<sub>示例数据均为虚构。左列自上而下：今日课表、调课对比、通知、军训；右列：明日课表与建议闹钟、下节课、考试日、校运会。</sub>

## 快速开始

需要 **Node ≥ 20**、**Rust（stable）**，以及一个通过 QQ 开放平台认证的机器人（拿到 `app_id` 和 `ClientSecret`，开通群消息、单聊消息、富媒体、主动消息；沙箱阶段把测试群和自己加进沙箱名单）。

### 1. 起渲染服务

```bash
cd bot/render
npm ci                                    # 同时下载 Inter / Noto Sans SC 字体子集
npx playwright install chromium
npm start                                 # http://127.0.0.1:8787
```

只想先出一张图看看：

```bash
cd bot/render
node ../render.mjs ../../demo/timetable.json 2026-10-14 day day.png
```

### 2. 配置并启动机器人

```bash
cd bot/rust
cargo build --release -p gaga-bot
cp ../config.example.toml config.toml     # 填 app_id、super_admins
GAGA_CLIENT_SECRET=你的ClientSecret ./target/release/gaga-bot config.toml
```

第一次在单聊里给机器人发消息后，日志里会打出你的 openid，填进 `super_admins`（超级管理员可以管理所有群）。

### 3. Windows 一键部署

```powershell
powershell -ExecutionPolicy Bypass -File bot\deploy\windows\build.ps1 -OutDir C:\gaga-bot
[Environment]::SetEnvironmentVariable('GAGA_CLIENT_SECRET','<secret>','Machine')
# 编辑 C:\gaga-bot\config.toml 之后，以管理员身份执行：
powershell -ExecutionPolicy Bypass -File bot\deploy\windows\install-tasks.ps1 -Dir C:\gaga-bot
```

脚本会构建 exe、复制渲染服务并安装 Chromium、注册两个开机自启的计划任务 `GagaRender` 与 `GagaBot`（崩溃 1 分钟后自动重启），日志写在 `C:\gaga-bot\logs\`。卸载加 `-Uninstall`。

### 4. 绑定群

1. 单聊发 `/bind`，拿到一个 3 分钟内有效的一次性验证码；
2. 把机器人拉进群，在群里发 `@机器人 /bind 验证码`（需要群主或管理员）；
3. 单聊收到确认。之后所有管理都在单聊里完成。

绑好后在单聊发 `/test`，机器人会立刻把今天的早报、晚报、周报、下节课四张图推到群里（不计入定时推送记录）。如果在群里 `@机器人` 没有反应，先用 `RUST_LOG=info` 看日志里有没有网关事件。

## 单聊指令

底部菜单：预览 / 调课 / 状态 / 更多。也可以直接发文字，开头的斜杠可省略；只绑了一个群时不用写群号，多个群时在命令开头或末尾加 `#2` 选择绑定序号。

| 指令 | 作用 |
| --- | --- |
| `/停课 明天 英语` | 实际日期停掉一门课（逐节取消，连堂也能只停其中一节） |
| `/调课 10-16 创新创业 到 10-13 5 2#A203` | 把某天的课改到另一天另一节，可顺带换教室 |
| `/加课 10-17 6-7 英语` | 只在指定日期多上一门课 |
| `/补课 10-17 10-14 英语` | 10-17 这天补 10-14 的课（按 10-14 的周次与星期） |
| `/补课 10-10 10-07` · `/恢复 10-14 英语` | 整日对调 / 恢复停课 |
| `/军训` · `/军训 作息` · `/军训 加 11-26 19:30-20:30 紧急集合 操场` | 查看、修改军训日程；`/军训 停 明天 下午`、`/军训 恢复 明天` 临时取消 |
| `/预览 明天 6` | 预览指定日期、指定模式的图片，只回自己 |
| `/通知 明天 14:30 到大礼堂开会` | 生成一张通知图，确认后推群 |
| `/调整` · `/撤销` · `/确认` · `/放弃` | 查看/回退课表，或处理待确认的推群任务（10 分钟有效） |

停课、调课、加课、补课和恢复会立即保存，并生成 10 分钟有效的推群待确认；连续改几笔再一起 `/确认` 即可。完整的 JSON 指令列表见 [docs/commands.md](docs/commands.md)。

## 课表 JSON

课表与 [嘎嘎课程表](https://github.com/shuakami/timetable) 导出的 JSON 同一格式，可直接用 `/调整` 或 `set_timetable` 替换，也可以放进 `demo/` 里本地渲染。字段说明见 [demo/timetable.json](demo/timetable.json)。

```json
{
  "tableName": "示例班级课表",
  "startDate": "2026-09-07",
  "totalWeeks": 16,
  "timeSlots": [{ "node": 1, "startTime": "08:00", "endTime": "08:40" }],
  "courses": [
    { "name": "高等数学A", "day": 1, "startNode": 1, "step": 2, "weeks": [1, 2],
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

## 推送规则

进程内每分钟检查一次，时区默认 `Asia/Shanghai`。早报默认 07:00、晚报 21:30、周报周日 20:00；停机错过的推送在窗口内补发（早报 3 小时、晚报 2 小时、周报 6 小时），`sent_log` 保证同一次只发一条。

「下节课」在每节课开课前 `lead` 分钟（默认 15）推一张：一天按 ≥60 分钟的空档切成上午 / 下午 / 晚上几段，午休后或晚饭后的第一节课在开课前 `lead_first` 分钟（默认 30）额外再推一张；早上第一节交给早报，不重复推；连堂不单独推。文案随间隔切换（段首、≤10 分钟、≤30 分钟、更长、最后一节），同教室时提示「无需更换教室」。

## 工作方式

```mermaid
flowchart LR
  QQ["QQ 群 · 单聊"] <-->|"网关事件与 OpenAPI"| BOT["gaga-bot（Rust）"]
  BOT <-->|"课表 / 历史 / 推送记录"| DB[("gaga.db")]
  BOT -->|"POST /render · /schedule"| R["render 服务（Node + Playwright）"]
  R -->|"PNG / 当天课程"| BOT
  classDef warm fill:#F7F7F6,stroke:#D9D6D3,color:#1B1C20;
  class QQ,BOT,DB,R warm;
```

- `gaga-bot`：网关事件、单聊指令、课表模型、推送调度、群绑定，全部在一个进程里；每次推送从 SQLite 读取当前绑定的课表版本，所以改完课表不用重启。
- `render`：无状态的本地服务，`/render` 把课表与日期渲染成 PNG，`/schedule` 返回某天的课程供机器人决定什么时候推「下节课」。
- 没有内容时 `/render` 返回 204，机器人直接跳过这一次推送；所有版式在 `bot/render/page.mjs` 里，一套设计语言。

## 配置

`config.example.toml` 复制为 `config.toml`：

| 字段 | 默认 | 说明 |
| --- | --- | --- |
| `app_id` | — | QQ 机器人 AppID |
| `client_secret_env` | `GAGA_CLIENT_SECRET` | 读取 ClientSecret 的环境变量名，不把密钥写进文件 |
| `verified` | `false` | 机器人是否已通过平台认证（决定主动消息限额） |
| `database` | `gaga.db` | SQLite 路径 |
| `render_url` | `http://127.0.0.1:8787` | 渲染服务地址 |
| `timezone` | `Asia/Shanghai` | 推送时区 |
| `super_admins` | `[]` | 超级管理员的单聊 openid，可管理所有群 |
| `setup_menu` | `true` | 启动时设置单聊底部菜单 |
| `log_dir` | 无 | 写日志文件的目录，不填只写 stderr |
| `api_base` | 平台默认 | 覆盖 API 域名（沙箱调试用） |

## 开发

```bash
cd bot/rust && cargo fmt --all && cargo clippy --all-targets && cargo test
cd bot/render && npm test
```

`bot/render/test.mjs` 覆盖停课 / 补课 / 调休 / 考试等排版逻辑；也可以直接调用命令行出图（`day` / `evening` / `week` / `changes` / `notice` / `next`，用法见 `bot/render.mjs` 文件头）。

```text
.
├─ bot/
│  ├─ rust/
│  │  ├─ crates/qqbot/         QQ 开放平台 SDK：鉴权、网关、消息、富媒体、菜单、限频
│  │  └─ crates/gaga-bot/      机器人本体：指令、课表模型、推送调度、绑定
│  ├─ render/                  渲染服务（Node + Playwright）
│  │  ├─ page.mjs              所有版式：数据 → HTML
│  │  ├─ server.mjs            /render · /schedule · /health
│  │  └─ fonts/                字体下载脚本
│  ├─ render.mjs               命令行出图
│  ├─ config.example.toml
│  └─ deploy/windows/          构建与计划任务脚本
├─ demo/timetable.json         虚构示例课表
├─ docs/                       banner、截图、JSON 指令参考
└─ public/icon.png
```

## 许可证

[GPL-3.0](LICENSE)。与[嘎嘎课程表](https://github.com/shuakami/timetable)及作者的其它开源项目保持一致。
