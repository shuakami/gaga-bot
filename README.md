[![嘎嘎课表机器人，用 QQ 群收课表和上课提醒](site/assets/gaga-banner.png)](docs/guide.md)

# 嘎嘎课表机器人

每天早上，机器人把今天的课表发到班级 QQ 群。快上课时，再提醒大家几点上课、去哪间教室。晚上还有明天的第一节课和建议闹钟。

**[部署机器人](docs/deploy.md) · [绑定班级群](docs/guide.md) · [单聊指令](docs/guide.md#单聊指令) · [九种推送图](docs/gallery.md) · [JSON 参考](docs/commands.md)**

[![GPL-3.0](https://img.shields.io/badge/license-GPL--3.0-3674df?style=flat-square)](LICENSE)
![Rust](https://img.shields.io/badge/Rust-stable-313947?style=flat-square)
![Node](https://img.shields.io/badge/Node.js-20%2B-38815a?style=flat-square)
[![嘎嘎课程表](https://img.shields.io/badge/课表格式-嘎嘎课程表-417af2?style=flat-square)](https://github.com/shuakami/timetable)

## 群里什么时候收到课表？

| 默认时间 | 推送 | 同学能看到什么 |
| --- | --- | --- |
| 每天 07:00 | [早报](docs/screenshots/day.png) | 今天几节课、几点下课、每节课在哪上 |
| 课前 15 分钟 | [下节课](docs/screenshots/next.png) | 还剩几分钟、要不要换教室 |
| 每天 21:30 | [晚报](docs/screenshots/evening.png) | 明天的课表、第一节课和建议闹钟 |
| 周日 20:00 | [周报](docs/screenshots/week.png) | 下周哪天课最多、哪些时段有空 |

每个群可以[单独设置时间](docs/guide.md#推送时间)。相邻两门课间隔满一小时，下一门课开始前 30 分钟还会多提醒一次。考试、军训和校运会也有[各自的版式](docs/gallery.md)。

<p align="center">
  <img src="docs/screenshots/evening.png" width="48%" alt="晚报，明天三节课，建议七点半起床">
  <img src="docs/screenshots/next.png" width="48%" alt="下节课，程序设计基础，东校区 3 栋 C305">
</p>

## 临时调课，班委怎么发？

在 QQ 单聊里给机器人发 `/停课 明天 英语`，它会立即更新课表。还有几门课要改，可以接着发。用 `/调整` 核对变动，10 分钟内发 `/确认`，群里就会收到一张[调课对比图](docs/screenshots/changes.png)。

改错了用 `/撤销` 回退一版。只想取消这次群通知，用 `/放弃`，已保存的改动仍会用于后续推送。

[调课、加课和补课示例 →](docs/guide.md#单聊指令)

## 跑起来

已有机器人？直接从[绑定班级群](docs/guide.md)开始。自己部署需要 Rust stable、Node.js 20+ 和一个 QQ 开放平台机器人。Windows 用户可以用[构建与自启脚本](docs/deploy.md#windows)。

在仓库根目录执行下面的命令，用[示例课表](demo/timetable.json)生成第一张课表图。

```bash
cd bot/render
npm ci
npx playwright install chromium
node ../render.mjs ../../demo/timetable.json 2026-10-14 day day.png
npm start
```

保持渲染服务运行，从仓库根目录打开第二个终端，按[配置说明](docs/deploy.md)填写 AppID 和环境变量。

```bash
cd bot/rust
cargo build --release -p gaga-bot
cp -n ../config.example.toml config.toml
# 编辑 config.toml 并设置 GAGA_CLIENT_SECRET 后启动
./target/release/gaga-bot config.toml
```

1. 群主或管理员单聊发送 `/bind`，3 分钟内在群里发送 `@机器人 /bind 验证码`。
2. 从[嘎嘎课程表](https://github.com/shuakami/timetable)导出 JSON，按[导入示例](docs/guide.md#导入课表)用 `set_timetable` 写入。
3. 单聊发送 `/预览 明天` 检查课表。`/test` 会向群里发送测试图片，适合在测试群使用。

## 项目结构

Rust 进程负责 QQ 消息、群绑定和推送调度。Node.js 服务复用 Chromium 生成图片。课表、历史版本和发送记录保存在本机 SQLite 数据库里。

| 目录 | 用途 |
| --- | --- |
| [bot/rust](bot/rust) | QQ SDK、单聊指令、调度与数据存储 |
| [bot/render](bot/render) | 课表计算与图片渲染 |
| [bot/deploy/windows](bot/deploy/windows) | Windows 构建与计划任务 |
| [demo](demo) | 示例课表 |
| [site](site) | 官网和使用文档，下载后用浏览器打开 `site/index.html` |

[开发与配置](docs/deploy.md#工作方式) · [课表字段](docs/timetable.md) · [GPL-3.0](LICENSE)
