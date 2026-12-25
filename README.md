[![嘎嘎课表机器人，用 QQ 群收课表和上课提醒](site/assets/gaga-banner.png)](docs/guide.md)

# 嘎嘎课表机器人

嘎嘎课表机器人基于 QQ 开放平台，支持向 QQ 群定时推送课程表、课前提醒和调课通知。管理员可通过单聊导入课表、调整课程和设置各群的推送时间。

[部署文档](docs/deploy.md) · [使用指南](docs/guide.md) · [单聊指令](docs/guide.md#单聊指令) · [推送示例](docs/gallery.md) · [JSON 指令参考](docs/commands.md)

[![GPL-3.0](https://img.shields.io/badge/license-GPL--3.0-3674df?style=flat-square)](LICENSE)
![Rust](https://img.shields.io/badge/Rust-stable-313947?style=flat-square)
![Node](https://img.shields.io/badge/Node.js-20%2B-38815a?style=flat-square)
[![嘎嘎课程表](https://img.shields.io/badge/课表格式-嘎嘎课程表-417af2?style=flat-square)](https://github.com/shuakami/timetable)

## 推送规则

| 推送类型 | 默认时间 | 推送内容 |
| --- | --- | --- |
| [早报](docs/screenshots/day.png) | 每天 07:00 | 当日课程、上课时间、教室及下课时间 |
| [课前提醒](docs/screenshots/next.png) | 课前 15 分钟 | 距上课的剩余时间、课程名称及教室变更提示 |
| [晚报](docs/screenshots/evening.png) | 每天 21:30 | 次日课表、首节课时间及建议闹钟 |
| [周报](docs/screenshots/week.png) | 周日 20:00 | 下周课程分布及各日课时安排 |

各群可[单独设置推送时间](docs/guide.md#推送时间)。默认情况下，相邻两门课间隔达到 60 分钟时，机器人会在下一门课开始前 30 分钟额外提醒一次。

## 推送示例

下图分别为晚报和课前提醒。考试、军训、校运会及调课通知等示例见[推送图集](docs/gallery.md)。

<p align="center">
  <img src="docs/screenshots/evening.png" width="48%" alt="晚报，明天三节课，建议七点半起床">
  <img src="docs/screenshots/next.png" width="48%" alt="下节课，程序设计基础，东校区 3 栋 C305">
</p>

## 课程调整

管理员可在 QQ 单聊中发送停课、调课、加课、补课和恢复指令。机器人会立即保存修改，并在后续定时推送中使用更新后的课表。

| 指令 | 功能 |
| --- | --- |
| `/停课 明天 英语` | 取消次日的英语课 |
| `/调整` | 查看未来 14 天的课程变动 |
| `/确认` | 将本次变动汇总为[调课对比图](docs/screenshots/changes.png)并发送至群聊 |
| `/放弃` | 取消待发送的群通知，保留已保存的课表修改 |
| `/撤销` | 将课表回退至上一版本 |

连续修改多门课程后，可在最后一次修改后的 10 分钟内发送 `/确认`，合并推送变更。完整指令及参数见[单聊指令](docs/guide.md#单聊指令)。

## 快速开始

部署需要 Rust stable、Node.js 20 及以上版本，以及具备群消息、单聊消息、富媒体和主动消息权限的 QQ 开放平台机器人。Windows 部署可使用[构建与自启脚本](docs/deploy.md#windows)。

### 1. 启动渲染服务

在仓库根目录执行下面的命令，用[示例课表](demo/timetable.json)生成课表图片并启动服务。

```bash
cd bot/render
npm ci
npx playwright install chromium
node ../render.mjs ../../demo/timetable.json 2026-10-14 day day.png
npm start
```

### 2. 配置并启动机器人

保持渲染服务运行，在仓库根目录打开另一个终端。首次启动前，按[配置说明](docs/deploy.md#启动机器人)填写 AppID 并设置环境变量。

```bash
cd bot/rust
cargo build --release -p gaga-bot
cp -n ../config.example.toml config.toml
# 编辑 config.toml 并设置 GAGA_CLIENT_SECRET 后启动
./target/release/gaga-bot config.toml
```

### 3. 群绑定与课表导入

1. 群主或管理员在单聊中发送 `/bind` 获取验证码，3 分钟内在目标群发送 `@机器人 /bind 验证码`。
2. 从[嘎嘎课程表](https://github.com/shuakami/timetable)导出 JSON 文件，通过 `set_timetable` [导入课表](docs/guide.md#导入课表)。
3. 在单聊中发送 `/预览 明天` 核对课表。`/test` 会向目标群发送测试图片，建议在测试群使用。

## 项目结构

Rust 进程负责 QQ 消息、群绑定和推送调度。Node.js 服务复用 Chromium 生成图片。课表、历史版本和发送记录保存在本地 SQLite 数据库中。

| 目录 | 用途 |
| --- | --- |
| [bot/rust](bot/rust) | QQ SDK、单聊指令、调度与数据存储 |
| [bot/render](bot/render) | 课表计算与图片渲染 |
| [bot/deploy/windows](bot/deploy/windows) | Windows 构建与计划任务 |
| [demo](demo) | 示例课表 |
| [site](site) | 官网和使用文档，下载后用浏览器打开 `site/index.html` |

[工作方式](docs/deploy.md#工作方式) · [配置项](docs/deploy.md#配置) · [课表格式](docs/timetable.md) · [开发与测试](docs/deploy.md#开发)

## 许可证

[GPL-3.0](LICENSE)
