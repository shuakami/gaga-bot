@echo off
setlocal
chcp 65001 >nul
cd /d "%~dp0"
"runtime\node.exe" start.mjs
if errorlevel 1 (
  pause
  exit /b 1
)
