#Requires -RunAsAdministrator
<#
.SYNOPSIS
    Runs Zingy when Windows starts, without anyone signing in.
.DESCRIPTION
    Creates a scheduled task that runs the program with a limited system account
    and starts it again if it fails. The .env file must be next to the program.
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

# Only administrators, Windows and the service account can read the passwords.
# S-1-5-32-544: Administrators. S-1-5-18: SYSTEM. S-1-5-19: LOCAL SERVICE.
icacls $settings /inheritance:r /grant:r '*S-1-5-32-544:F' '*S-1-5-18:F' '*S-1-5-19:R' | Out-Null
if ($LASTEXITCODE -ne 0) { throw "Can't protect $settings" }

# Through cmd, to keep the log in a file.
$logs = Join-Path $folder 'logs'
New-Item -ItemType Directory -Force $logs | Out-Null
# The first log has the link to create the first account.
icacls $logs /inheritance:r /grant:r '*S-1-5-32-544:(OI)(CI)F' '*S-1-5-18:(OI)(CI)F' '*S-1-5-19:(OI)(CI)M' | Out-Null
if ($LASTEXITCODE -ne 0) { throw "Can't protect $logs" }
$command = '/d /c ""{0}" >> "{1}" 2>&1"' -f $file.FullName, (Join-Path $logs 'zingy.log')

$action = New-ScheduledTaskAction -Execute "$env:SystemRoot\System32\cmd.exe" -Argument $command -WorkingDirectory $folder
$trigger = New-ScheduledTaskTrigger -AtStartup
$account = New-ScheduledTaskPrincipal -UserId 'S-1-5-19' -LogonType ServiceAccount
$options = New-ScheduledTaskSettingsSet -RestartCount 999 -RestartInterval (New-TimeSpan -Minutes 1) `
    -ExecutionTimeLimit ([TimeSpan]::Zero) -AllowStartIfOnBatteries -DontStopIfGoingOnBatteries
Register-ScheduledTask -TaskName $TaskName -Action $action -Trigger $trigger -Principal $account -Settings $options -Force | Out-Null
Start-ScheduledTask -TaskName $TaskName
Write-Output "$TaskName is running. Log: $logs\zingy.log"
