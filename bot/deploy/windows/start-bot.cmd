@echo off
rem gaga-bot：读同目录 config.toml；ClientSecret 从环境变量 GAGA_CLIENT_SECRET 读
cd /d "%~dp0"
if not defined GAGA_CLIENT_SECRET (
  echo GAGA_CLIENT_SECRET 未设置 1>&2
  exit /b 1
)
gaga-bot.exe config.toml
