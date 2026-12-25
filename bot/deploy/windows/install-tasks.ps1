# 把渲染服务和 gaga-bot 注册为「开机自启 + 崩溃自动重启」的计划任务（需管理员）。
# 用法：powershell -ExecutionPolicy Bypass -File install-tasks.ps1 -Dir C:\gaga-bot
# 卸载：install-tasks.ps1 -Dir C:\gaga-bot -Uninstall
param(
  [Parameter(Mandatory)][string]$Dir,
  [switch]$Uninstall
)

$ErrorActionPreference = 'Stop'
$Dir = (Resolve-Path $Dir).Path
$tasks = @(
  @{ Name = 'GagaRender'; Cmd = "$Dir\start-render.cmd" },
  @{ Name = 'GagaBot';    Cmd = "$Dir\start-bot.cmd" }
)

foreach ($t in $tasks) {
  if (Get-ScheduledTask -TaskName $t.Name -ErrorAction SilentlyContinue) {
    Stop-ScheduledTask -TaskName $t.Name -ErrorAction SilentlyContinue
    Unregister-ScheduledTask -TaskName $t.Name -Confirm:$false
    Write-Host "removed $($t.Name)"
  }
}
if ($Uninstall) { return }

if (-not $env:GAGA_CLIENT_SECRET) {
  throw "先以机器级环境变量设置 GAGA_CLIENT_SECRET：[Environment]::SetEnvironmentVariable('GAGA_CLIENT_SECRET','...','Machine')"
}

foreach ($t in $tasks) {
  $action   = New-ScheduledTaskAction -Execute 'cmd.exe' -Argument "/c `"$($t.Cmd)`" >> `"$Dir\logs\$($t.Name).out.log`" 2>&1" -WorkingDirectory $Dir
  $trigger  = New-ScheduledTaskTrigger -AtStartup
  $settings = New-ScheduledTaskSettingsSet -RestartCount 999 -RestartInterval (New-TimeSpan -Minutes 1) `
                -ExecutionTimeLimit ([TimeSpan]::Zero) -MultipleInstances IgnoreNew -StartWhenAvailable
  $principal = New-ScheduledTaskPrincipal -UserId 'SYSTEM' -RunLevel Highest
  Register-ScheduledTask -TaskName $t.Name -Action $action -Trigger $trigger -Settings $settings -Principal $principal | Out-Null
  Write-Host "registered $($t.Name)"
}

New-Item -ItemType Directory -Force -Path "$Dir\logs" | Out-Null
Start-ScheduledTask -TaskName 'GagaRender'
Start-Sleep -Seconds 5
Start-ScheduledTask -TaskName 'GagaBot'
Write-Host "started. 查看：Get-ScheduledTask GagaRender,GagaBot | Get-ScheduledTaskInfo"
