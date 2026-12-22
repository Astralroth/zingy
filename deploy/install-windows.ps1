#Requires -RunAsAdministrator
<#
.SYNOPSIS
    Runs Zingy when Windows starts, without anyone signing in.
.DESCRIPTION
    Creates a scheduled task that runs the program with a limited system account and
    checks every minute that it is still running. The .env file must be next to the
    program. If it has no LOG_DIR, this adds it, to keep the logs in the logs folder.
    Run it again after changing .env. To update the program, first stop it with
    Stop-ScheduledTask Zingy and Disable-ScheduledTask Zingy.
.EXAMPLE
    .\install-windows.ps1 -Program C:\zingy\zingy.exe
#>
param(
    [Parameter(Mandatory)] [string] $Program,
    [string] $TaskName = 'Zingy'
)
$ErrorActionPreference = 'Stop'

$file = Get-Item -LiteralPath $Program
$folder = $file.DirectoryName
$settings = Join-Path $folder '.env'
if (-not (Test-Path -LiteralPath $settings)) { throw "Missing $settings" }

# Without a console, the logs need a folder.
if (-not (Select-String -LiteralPath $settings -Pattern '^\s*LOG_DIR=' -Quiet)) {
    [IO.File]::AppendAllText($settings, "`nLOG_DIR='logs'`n")
}

# Only administrators, Windows and the service account can read the passwords.
# S-1-5-32-544: Administrators. S-1-5-18: SYSTEM. S-1-5-19: LOCAL SERVICE.
icacls $settings /inheritance:r /grant:r '*S-1-5-32-544:F' '*S-1-5-18:F' '*S-1-5-19:R' | Out-Null
if ($LASTEXITCODE -ne 0) { throw "Can't protect $settings" }

$logs = Join-Path $folder 'logs'
New-Item -ItemType Directory -Force $logs | Out-Null
# The first log has the link to create the first account.
icacls $logs /inheritance:r /grant:r '*S-1-5-32-544:(OI)(CI)F' '*S-1-5-18:(OI)(CI)F' '*S-1-5-19:(OI)(CI)M' | Out-Null
if ($LASTEXITCODE -ne 0) { throw "Can't protect $logs" }

$action = New-ScheduledTaskAction -Execute $file.FullName -WorkingDirectory $folder
# The second one starts it again if it stopped. While it runs, it does nothing.
$triggers = @(
    New-ScheduledTaskTrigger -AtStartup
    New-ScheduledTaskTrigger -Once -At (Get-Date) -RepetitionInterval (New-TimeSpan -Minutes 1)
)
$account = New-ScheduledTaskPrincipal -UserId 'S-1-5-19' -LogonType ServiceAccount
$options = New-ScheduledTaskSettingsSet -MultipleInstances IgnoreNew `
    -ExecutionTimeLimit ([TimeSpan]::Zero) -AllowStartIfOnBatteries -DontStopIfGoingOnBatteries
if (Get-ScheduledTask -TaskName $TaskName -ErrorAction SilentlyContinue) { Stop-ScheduledTask -TaskName $TaskName }
Register-ScheduledTask -TaskName $TaskName -Action $action -Trigger $triggers -Principal $account -Settings $options -Force | Out-Null
Start-ScheduledTask -TaskName $TaskName
Write-Output "$TaskName was started. Its logs are in $logs"
