<#
.SYNOPSIS
    Builds Zingy and leaves everything a Windows server needs in a .zip file.
.DESCRIPTION
    The program includes the C++ runtime, so the server doesn't need to have anything
    installed. The first build takes several minutes. If it runs out of memory, use
    fewer -Jobs. The .env file is never included: it is created on the server.
.EXAMPLE
    .\package.ps1 -Jobs 2
#>
param(
    [string] $Output = (Join-Path $PSScriptRoot '..\dist'),
    [ValidateRange(1, 256)] [int] $Jobs = [Environment]::ProcessorCount
)
$ErrorActionPreference = 'Stop'
$root = Split-Path $PSScriptRoot
$target = 'x86_64-pc-windows-msvc'

$variable = 'CARGO_TARGET_X86_64_PC_WINDOWS_MSVC_RUSTFLAGS'
$before = [Environment]::GetEnvironmentVariable($variable)
Push-Location $root
try {
    [Environment]::SetEnvironmentVariable($variable, '-C target-feature=+crt-static')
    # With --target, these files are kept apart from the ones of normal builds.
    cargo build --release --locked -p demo --target $target -j $Jobs
    if ($LASTEXITCODE -ne 0) { throw 'The build failed' }
    $metadata = cargo metadata --format-version 1 --no-deps --locked | ConvertFrom-Json
    if ($LASTEXITCODE -ne 0) { throw "Can't read the project" }
}
finally {
    [Environment]::SetEnvironmentVariable($variable, $before)
    Pop-Location
}
$version = ($metadata.packages | Where-Object name -eq 'demo').version

New-Item -ItemType Directory -Force $Output | Out-Null
$zip = Join-Path (Resolve-Path $Output) "zingy-$version-windows-x64.zip"
$folder = Join-Path ([IO.Path]::GetTempPath()) "zingy-$([guid]::NewGuid())"
New-Item -ItemType Directory $folder | Out-Null
try {
    Copy-Item (Join-Path $metadata.target_directory "$target\release\demo.exe") "$folder\zingy.exe"
    Copy-Item (Join-Path $root '.env.example') $folder
    foreach ($name in 'README.md', 'install-windows.ps1', 'backup-sqlserver.ps1', 'Caddyfile', 'nginx.conf') {
        Copy-Item (Join-Path $PSScriptRoot $name) $folder
    }
    Copy-Item (Join-Path $PSScriptRoot 'iis') $folder -Recurse
    Compress-Archive -Path (Get-ChildItem $folder -Force).FullName -DestinationPath $zip -Force
}
finally {
    Remove-Item -LiteralPath $folder -Recurse -Force
}
Write-Output $zip
