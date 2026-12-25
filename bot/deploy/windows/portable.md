# 嘎嘎课表机器人 Windows x64

使用已安装 Microsoft Edge 或 Google Chrome 的 64 位 Windows 电脑。请先在 QQ 开放平台创建机器人，开通群消息、单聊消息、富媒体和主动消息权限。

## 首次启动

1. 将整个压缩包解压到可写目录，打开 GaGaBot 文件夹。
2. 双击 start.cmd，输入机器人的 AppID 和 ClientSecret。输入密钥时屏幕会隐藏字符。
3. 保持窗口打开，单聊机器人发送 /帮助 检查连接。
4. 将机器人加入 QQ 群，单聊发送 /bind，再按回复中的提示完成绑定。

AppID 保存在 config.toml。每次启动时输入 ClientSecret，也可以预先设置当前进程的 GAGA_CLIENT_SECRET 环境变量。按 Ctrl+C 停止服务。

## 配置与更新

修改 AppID 时，编辑 config.toml 中的 app_id 后重启。更新前先停止服务，备份 config.toml 和 gaga.db，再将两份文件复制到新版目录。

如果浏览器装在自定义目录，使用 CHROME 环境变量指定浏览器程序的完整路径。渲染服务默认使用本机端口 8787。可在解压目录打开终端执行下方命令，检查示例课表能否渲染。

    .\runtime\node.exe start.mjs --check

使用指南 https://github.com/shuakami/gaga-bot/blob/main/docs/guide.md
源码与许可 https://github.com/shuakami/gaga-bot
