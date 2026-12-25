# 构建 Windows 运行目录。使用专用目录，已有 config.toml 和数据库会保留。
param([string]$OutDir = "$PSScriptRoot\..\..\dist")

$ErrorActionPreference = 'Stop'
$root = Resolve-Path "$PSScriptRoot\..\.."

Write-Host "==> cargo build --release"
Push-Location "$root\rust"
try {
    cargo build --locked --release -p gaga-bot
    if ($LASTEXITCODE -ne 0) { throw "cargo build failed ($LASTEXITCODE)" }
} finally {
    Pop-Location
}

# 计划任务以 SYSTEM 运行。浏览器随 Playwright 一起复制，避免依赖构建账户的缓存。
$previousPath = $env:PLAYWRIGHT_BROWSERS_PATH
$env:PLAYWRIGHT_BROWSERS_PATH = '0'
try {
    Write-Host "==> install render dependencies"
    Push-Location "$root\render"
    try {
        npm ci
        if ($LASTEXITCODE -ne 0) { throw "npm ci failed ($LASTEXITCODE)" }
        npx playwright install chromium
        if ($LASTEXITCODE -ne 0) { throw "Chromium install failed ($LASTEXITCODE)" }
    } finally {
        Pop-Location
    }

    New-Item -ItemType Directory -Force -Path $OutDir | Out-Null
    Copy-Item "$root\rust\target\release\gaga-bot.exe" $OutDir -Force
    if (-not (Test-Path "$OutDir\config.toml")) {
        Copy-Item "$root\config.example.toml" "$OutDir\config.toml"
    }

    robocopy "$root\render" "$OutDir\render" /E /XD .cache /R:2 /W:1 | Out-Null
    if ($LASTEXITCODE -ge 8) { throw "Render copy failed ($LASTEXITCODE)" }
    Copy-Item "$root\..\public\icon.png" "$OutDir\render\icon.png" -Force
    Copy-Item "$PSScriptRoot\start-render.cmd", "$PSScriptRoot\start-bot.cmd" $OutDir -Force

    # 在部署目录里实际启动一次，缺少图标或浏览器时直接报错。
    Push-Location "$OutDir\render"
    try {
        node --input-type=module -e "import { Renderer } from './browser.mjs'; const r = await new Renderer().start(); await r.close()"
        if ($LASTEXITCODE -ne 0) { throw "Renderer startup failed ($LASTEXITCODE)" }
    } finally {
        Pop-Location
    }
} finally {
    $env:PLAYWRIGHT_BROWSERS_PATH = $previousPath
}

Write-Host "done -> $OutDir"
Write-Host "Next: edit config.toml, set GAGA_CLIENT_SECRET and run install-tasks.ps1."
