[![嘎嘎课表机器人，QQ 群课表与课前提醒](site/assets/gaga-banner.png)](docs/guide.md)

<h1 align="center">嘎嘎课表机器人</h1>
<p align="center">简洁而美观的课程推送机器人。</p>

<p align="center">
  <strong><a href="https://github.com/shuakami/gaga-bot/releases/latest/download/GaGaBot-Windows-x64.zip">下载 Windows x64 版</a></strong>
  &emsp;<a href="docs/guide.md">使用指南</a>
  &emsp;<a href="docs/deploy.md">部署文档</a>
  &emsp;<a href="https://github.com/shuakami/gaga-bot/releases">版本记录</a>
</p>

## 课程推送

每天早晚，机器人将课表发到 QQ 群。晚报根据次日第一节课的时间建议闹钟，课前提醒会列出教室、上课时间和剩余分钟数。每个群都可以单独[设置推送时间](docs/guide.md#推送时间)。

<p align="center">
  <a href="docs/screenshots/evening.png"><img src="docs/screenshots/evening.png" width="48%" alt="晚报，明天三节课，建议七点半起床"></a>
  &nbsp;
  <a href="docs/screenshots/next.png"><img src="docs/screenshots/next.png" width="48%" alt="课前提醒，14:30 在东校区 3 栋 C305 上程序设计基础"></a>
</p>

[查看全部九种推送示例](docs/gallery.md)

## 快速开始

群里已有机器人时，群主或管理员可以直接[绑定群聊](docs/guide.md#绑定班级群)。自行部署请先在 [QQ 开放平台](https://q.qq.com/)创建机器人，开通群消息、单聊消息、富媒体和主动消息权限。

### Windows

1. [下载 Windows x64 便携版](https://github.com/shuakami/gaga-bot/releases/latest/download/GaGaBot-Windows-x64.zip)，解压到可写目录。电脑上需装有 Edge 或 Chrome。
2. 双击 `start.cmd`，输入 AppID 和 ClientSecret。AppID 会保存在 `config.toml` 中。
3. 保持窗口打开，单聊机器人发送 `/帮助`，收到回复后即可绑定群聊。

便携包内置 Node.js、渲染依赖和字体。升级前备份 `config.toml` 和 `gaga.db`。需要开机自启时参阅 [Windows 服务部署](docs/deploy.md#windows)。

<details>
<summary>从源码部署（Rust 和 Node.js）</summary>

需要 Rust stable、Node.js 20 及以上版本。以下命令适用于 Bash。

#### 1. 启动渲染服务

在仓库根目录执行以下命令，用[示例课表](demo/timetable.json)生成 `day.png`，再启动渲染服务。

```bash
cd bot/render
npm ci
npx playwright install chromium
node ../render.mjs ../../demo/timetable.json 2026-10-14 day day.png
npm start
```

#### 2. 配置并启动机器人

保持渲染服务运行，在仓库根目录打开另一个终端。编译机器人并复制[示例配置](bot/config.example.toml)。

```bash
cd bot/rust
cargo build --release -p gaga-bot
cp -n ../config.example.toml config.toml
```

编辑 `bot/rust/config.toml`，将 `app_id` 改为机器人的 AppID。保存后在同一终端执行以下命令，按提示输入 ClientSecret。

```bash
read -rs -p "ClientSecret: " GAGA_CLIENT_SECRET
export GAGA_CLIENT_SECRET
echo
./target/release/gaga-bot config.toml
```

</details>

### 绑定群聊并导入课表

1. 将机器人加入 QQ 群。单聊发送 `/bind`，在 3 分钟内回到群聊，@机器人并发送 `/bind 验证码`。
2. 单聊发送 `/状态` 查看绑定序号。从[嘎嘎课程表](https://github.com/shuakami/timetable)导出 JSON，按[导入指南](docs/guide.md#导入课表)发送给机器人。
3. 发送 `/预览 明天` 核对次日课程。绑定多个群时，发送 `/预览 明天 #2` 可查看第二个群的课表。

## 推送时间

| 推送类型 | 默认时间 | 推送内容 |
| --- | --- | --- |
| [早报](docs/screenshots/day.png) | 每天 07:00 | 当日课程、上课时间、教室及下课时间 |
| [课前提醒](docs/screenshots/next.png) | 课前 15 分钟 | 距上课的剩余时间、课程名称及教室变更提示 |
| [晚报](docs/screenshots/evening.png) | 每天 21:30 | 次日课表、首节课时间及建议闹钟 |
| [周报](docs/screenshots/week.png) | 周日 20:00 | 下周课程分布及各日课时安排 |

以上时间均为北京时间。相邻课程间隔至少 60 分钟时，机器人会在下一门课开始前 30 分钟额外提醒一次。上方示例将课前提醒设为提前 10 分钟。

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

[JSON 指令参考](docs/commands.md)&emsp;[课表格式](docs/timetable.md)

## 项目结构

Rust 进程负责 QQ 消息、群绑定和推送调度。Node.js 服务复用 Chromium 生成图片。课表、历史版本和发送记录保存在本地 SQLite 数据库中。

| 目录 | 用途 |
| --- | --- |
| [bot/rust](bot/rust) | QQ SDK、单聊指令、调度与数据存储 |
| [bot/render](bot/render) | 课表计算与图片渲染 |
| [bot/deploy/windows](bot/deploy/windows) | Windows 构建与计划任务 |
| [demo](demo) | 示例课表 |
| [site](site) | 官网与使用文档，可在浏览器中打开 `site/index.html` |

[工作方式](docs/deploy.md#工作方式)&emsp;[配置项](docs/deploy.md#配置)&emsp;[开发与测试](docs/deploy.md#开发)

## 许可证

[GNU GPL v3.0](LICENSE)
