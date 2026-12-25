# 在 Windows 上一键构建：Rust 单 exe + 渲染服务依赖 + Chromium。
# 用法：powershell -ExecutionPolicy Bypass -File build.ps1 [-OutDir C:\gaga-bot]
param([string]$OutDir = "$PSScriptRoot\..\..\dist")

$ErrorActionPreference = 'Stop'
$root = Resolve-Path "$PSScriptRoot\..\.."

Write-Host "==> cargo build --release"
Push-Location "$root\rust"
cargo build --release -p gaga-bot
Pop-Location

Write-Host "==> npm ci + playwright chromium"
Push-Location "$root\render"
npm ci
npx playwright install chromium
Pop-Location

New-Item -ItemType Directory -Force -Path $OutDir | Out-Null
Copy-Item "$root\rust\target\release\gaga-bot.exe" $OutDir -Force
if (-not (Test-Path "$OutDir\config.toml")) { Copy-Item "$root\config.example.toml" "$OutDir\config.toml" }
robocopy "$root\render" "$OutDir\render" /MIR /XD node_modules\.cache | Out-Null
Copy-Item "$PSScriptRoot\start-render.cmd", "$PSScriptRoot\start-bot.cmd" $OutDir -Force

Write-Host "done -> $OutDir"
Write-Host "下一步：编辑 $OutDir\config.toml，设置环境变量 GAGA_CLIENT_SECRET，然后运行 install-tasks.ps1"
