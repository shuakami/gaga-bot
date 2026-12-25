@echo off
rem 渲染服务：Playwright 常驻 Chromium，127.0.0.1:8787
cd /d "%~dp0render"
set PLAYWRIGHT_BROWSERS_PATH=0
set RENDER_HOST=127.0.0.1
set RENDER_PORT=8787
node server.mjs
