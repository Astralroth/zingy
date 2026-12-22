<#
.SYNOPSIS
    Backs up a SQL Server database, checks the copy and deletes the old ones.
.DESCRIPTION
    Schedule it every night with Task Scheduler: SQL Server Express can't do it on
    its own. SQL Server writes the file, so its service account needs permission on
    the folder. Keep another copy on a different computer.
.EXAMPLE
    .\backup-sqlserver.ps1 -Server .\SQLEXPRESS -Database Zingy -Folder D:\backups
#>
param(
    [Parameter(Mandatory)] [string] $Server,
    [Parameter(Mandatory)] [ValidatePattern('^\w+$')] [string] $Database,
    [Parameter(Mandatory)] [string] $Folder,
    [ValidateRange(1, 3650)] [int] $KeepDays = 14
)
$ErrorActionPreference = 'Stop'

$file = Join-Path $Folder ('{0}-{1:yyyyMMdd-HHmmss}.bak' -f $Database, (Get-Date))
$path = $file.Replace("'", "''")
$sql = "BACKUP DATABASE [$Database] TO DISK = N'$path' WITH INIT, CHECKSUM; " +
    "IF @@ERROR = 0 RESTORE VERIFYONLY FROM DISK = N'$path' WITH CHECKSUM;"
sqlcmd -S $Server -E -b -Q $sql
if ($LASTEXITCODE -ne 0) { throw "The backup of $Database failed" }

# Only after a good copy, and only this script's own files.
Get-ChildItem -LiteralPath $Folder -Filter "$Database-*.bak" |
    Where-Object { $_.Name -match "^$Database-\d{8}-\d{6}\.bak$" -and $_.LastWriteTime -lt (Get-Date).AddDays(-$KeepDays) } |
    Remove-Item
Write-Output $file
