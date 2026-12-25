# 部署嘎嘎课表机器人

在 [QQ 开放平台](https://q.qq.com/)创建机器人，记下 AppID 和 ClientSecret，开通群消息、单聊消息、富媒体和主动消息权限。沙箱调试时，把测试群和自己的 QQ 号加入名单。

已加入机器人的群可直接查看[使用指南](guide.md)。

## Windows 便携版

<p>
  <a href="https://github.com/shuakami/gaga-bot/releases/latest/download/GaGaBot-Windows-x64.zip">
    <picture>
      <source media="(prefers-color-scheme: dark)" srcset="screenshots/download-dark.png">
      <img src="screenshots/download-light.png" width="218" height="46" alt="下载 Windows x64 版">
    </picture>
  </a>
</p>

[发布说明和校验文件](https://github.com/shuakami/gaga-bot/releases/latest)&emsp;[从源码部署](#获取源码)&emsp;[开机自启](#windows)

1. 在已安装 Edge 或 Chrome 的电脑上，将整个压缩包解压到可写目录。
2. 双击 `start.cmd`，按提示输入 AppID 和 ClientSecret。首次启动会生成 `config.toml`，以后只需输入密钥。
3. 保持窗口打开，单聊机器人发送 `/帮助`。收到回复后，[绑定班级群](guide.md#绑定班级群)并[导入课表](guide.md#导入课表)。

<details>
<summary>停止服务与更新版本</summary>

按 Ctrl+C 停止服务。更新前备份 `config.toml` 和 `gaga.db`，解压后将这两个文件放入新版目录。

</details>

## 获取源码

从源码部署需要 Rust stable 和 Node.js 20 及以上版本。

```bash
git clone https://github.com/shuakami/gaga-bot.git
cd gaga-bot
```

## 启动渲染服务

在仓库根目录执行。安装依赖时会下载字体，第一次可以先用示例生成 `day.png`。

```bash
cd bot/render
npm ci
npx playwright install chromium
node ../render.mjs ../../demo/timetable.json 2026-10-14 day day.png
npm start
```

保持终端运行。在浏览器打开 `http://127.0.0.1:8787/health`，返回 `{"ok":true}` 表示服务已就绪。

## 启动机器人

另开一个 Bash 终端，从仓库根目录执行。首次运行时把 `config.example.toml` 复制到运行目录，编辑 `config.toml`，把 `app_id` 换成自己的 AppID。

```bash
cd bot/rust
cargo build --release -p gaga-bot
cp -n ../config.example.toml config.toml
```

下面的命令会提示输入 ClientSecret。环境变量只在当前终端及其子进程生效。

```bash
read -rs -p "ClientSecret: " GAGA_CLIENT_SECRET
export GAGA_CLIENT_SECRET
./target/release/gaga-bot config.toml
```

单聊机器人发 `/帮助` 检查连接。需要管理所有群时，从日志取自己的单聊 openid，写入 `super_admins` 后重启。接下来[绑定班级群并导入课表](guide.md)。

## Windows

用管理员 PowerShell 从仓库根目录构建到专用目录。脚本会打包图标和 Chromium，并在部署目录启动一次浏览器验证安装。

```powershell
powershell -File bot\deploy\windows\build.ps1 -OutDir C:\gaga-bot
notepad C:\gaga-bot\config.toml
```

填好 `app_id` 后执行下面的命令。输入密钥后会设置机器级环境变量，并注册 `GagaRender` 与 `GagaBot` 两个开机任务。

```powershell
$secret = Read-Host 'ClientSecret' -AsSecureString
$env:GAGA_CLIENT_SECRET = [System.Net.NetworkCredential]::new('', $secret).Password
[Environment]::SetEnvironmentVariable('GAGA_CLIENT_SECRET', $env:GAGA_CLIENT_SECRET, 'Machine')
powershell -File bot\deploy\windows\install-tasks.ps1 -Dir C:\gaga-bot
Get-ScheduledTask GagaRender,GagaBot | Get-ScheduledTaskInfo
```

日志在 `C:\gaga-bot\logs`。任务异常退出后会在 1 分钟后重试。如果任务尚未读到新的机器环境变量，重启系统再检查日志。卸载计划任务时，在仓库根目录执行下方命令。

```powershell
powershell -File bot\deploy\windows\install-tasks.ps1 -Dir C:\gaga-bot -Uninstall
```

## 排查推送

- 群里 @ 无回应时，先单聊 `/帮助`，再在群里发 `@机器人 /ping`。用 `RUST_LOG=info` 启动机器人可查看网关事件。
- 渲染服务启动失败时，检查运行账号能否找到 Chromium。缺少中文字体时，从 `bot/render` 运行 `npm run fonts` 后重启服务。
- 查看[各群推送计划](guide.md#常见问题)。调度器每分钟检查一次。重启后早报可补发 3 小时，晚报 2 小时，周报 6 小时。`sent_log` 记录已处理的推送。
- 备份时停止机器人，复制运行目录内的 `gaga.db` 与配置文件。数据库包含课表、群绑定与推送历史。

## 工作方式

```mermaid
flowchart LR
  QQ["QQ 群与单聊"] <-->|"网关事件与 OpenAPI"| BOT["gaga-bot（Rust）"]
  BOT <-->|"课表 / 历史 / 推送记录"| DB[("gaga.db")]
  BOT -->|"POST /render, /schedule"| R["render 服务（Node + Playwright）"]
  R -->|"PNG / 当天课程"| BOT
  classDef warm fill:#F7F7F6,stroke:#D9D6D3,color:#1B1C20;
  class QQ,BOT,DB,R warm;
```

- `gaga-bot`：网关事件、单聊指令、课表模型、推送调度、群绑定，全部在一个进程里；每次推送从 SQLite 读取当前绑定的课表版本，所以改完课表不用重启。
- `render`：无状态的本地服务，`/render` 把课表与日期渲染成 PNG，`/schedule` 返回某天的课程供机器人决定什么时候推「下节课」。
- 没有内容时 `/render` 返回 204，机器人会跳过这次推送。`page.mjs` 生成页面，`cards.css` 控制推送图样式。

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
(cd bot/rust && cargo fmt --all --check && cargo clippy --all-targets && cargo test)
cd bot/render && npm test
```

`bot/render/test.mjs` 覆盖停课 / 补课 / 调休 / 考试等排版逻辑；也可以直接调用命令行出图（`day` / `evening` / `week` / `changes` / `notice` / `next`，用法见 `bot/render.mjs` 文件头）。

在仓库根目录运行以下命令，使用同一份示例课表更新推送图、README 和官网横幅。

```bash
node tools/render-gallery.mjs
node tools/render-banner.mjs
```

```text
.
├─ bot/
│  ├─ rust/
│  │  ├─ crates/qqbot/         QQ 开放平台 SDK：鉴权、网关、消息、富媒体、菜单、限频
│  │  └─ crates/gaga-bot/      机器人本体：指令、课表模型、推送调度、绑定
│  ├─ render/                  渲染服务（Node + Playwright）
│  │  ├─ page.mjs              将课表数据渲染为 HTML
│  │  ├─ cards.css             推送图片样式
│  │  ├─ server.mjs            /render, /schedule, /health
│  │  └─ fonts/                字体下载脚本
│  ├─ render.mjs               命令行出图
│  ├─ config.example.toml
│  └─ deploy/windows/          构建与计划任务脚本
├─ demo/timetable.json         虚构示例课表
├─ docs/                       banner、截图、JSON 指令参考
├─ public/icon.png
└─ site/                      静态官网和文档
```
