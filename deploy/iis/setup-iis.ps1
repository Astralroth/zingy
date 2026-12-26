#Requires -RunAsAdministrator
<#
.SYNOPSIS
    Creates an IIS site that puts HTTPS in front of Zingy.
.DESCRIPTION
    IIS must run on the same computer as Zingy, and needs two free Microsoft modules:
      URL Rewrite                  https://www.iis.net/downloads/microsoft/url-rewrite
      Application Request Routing  https://www.iis.net/downloads/microsoft/application-request-routing
    The certificate must already be in the computer's Personal store. List them with:
      Get-ChildItem Cert:\LocalMachine\My
    IIS doesn't renew certificates on its own. Run this again to use a new one.

    The proxy settings of Application Request Routing are shared by the whole server.
    Check them first if it already is a proxy for something else.

    Zingy compresses its own scripts and styles. IIS compresses the pages too if it has the
    feature "Dynamic Content Compression":
      Install-WindowsFeature Web-Dyn-Compression
.EXAMPLE
    .\setup-iis.ps1 -HostName customers.example.com -Thumbprint 0123456789ABCDEF0123456789ABCDEF01234567
#>
param(
    [Parameter(Mandatory)] [ValidatePattern('^[A-Za-z0-9.-]+$')] [string] $HostName,
    [Parameter(Mandatory)] [ValidatePattern('^[0-9A-Fa-f]{40}$')] [string] $Thumbprint,
    [string] $SiteName = 'Zingy',
    [string] $Folder = "$env:SystemDrive\inetpub\zingy"
)
$ErrorActionPreference = 'Stop'
Import-Module WebAdministration

foreach ($module in 'RewriteModule', 'ApplicationRequestRouting') {
    if (-not (Get-WebGlobalModule -Name $module)) { throw "Missing the IIS module $module. See Get-Help $PSCommandPath" }
}
$certificate = Get-Item "Cert:\LocalMachine\My\$Thumbprint"
if (-not $certificate.HasPrivateKey) { throw 'The certificate has no private key' }

# Keep the address the visitor typed, and send theirs without the port.
$appcmd = "$env:SystemRoot\System32\inetsrv\appcmd.exe"
& $appcmd set config -section:system.webServer/proxy `
    /enabled:true /preserveHostHeader:true /reverseRewriteHostInResponseHeaders:false `
    /includePortInXForwardedFor:false /commit:apphost
if ($LASTEXITCODE -ne 0) { throw "Can't set up Application Request Routing" }

# What other people change arrives in an answer that never ends. It can't wait until there is
# a lot to send, nor be compressed. Everything else works without it.
& $appcmd set config -section:system.webServer/proxy /responseBufferLimit:0 /commit:apphost
if ($LASTEXITCODE -ne 0) { Write-Warning 'In Application Request Routing, set the response buffer threshold to 0' }
$types = @{ PSPath = 'MACHINE/WEBROOT/APPHOST'; Filter = 'system.webServer/httpCompression/dynamicTypes' }
try {
    if (-not (Get-WebConfigurationProperty @types -Name '.' | ForEach-Object Collection | Where-Object mimeType -eq 'text/event-stream')) {
        Add-WebConfigurationProperty @types -Name '.' -Value @{ mimeType = 'text/event-stream'; enabled = $false }
    }
} catch { Write-Warning "In the dynamic compression of IIS, leave out text/event-stream: $_" }

New-Item -ItemType Directory -Force $Folder | Out-Null
Copy-Item (Join-Path $PSScriptRoot 'web.config') $Folder -Force

if (-not (Test-Path "IIS:\AppPools\$SiteName")) { New-WebAppPool -Name $SiteName | Out-Null }
Set-ItemProperty "IIS:\AppPools\$SiteName" -Name managedRuntimeVersion -Value ''
if (-not (Test-Path "IIS:\Sites\$SiteName")) {
    New-Website -Name $SiteName -PhysicalPath $Folder -ApplicationPool $SiteName -HostHeader $HostName -Port 80 | Out-Null
}
$https = @{ Name = $SiteName; Protocol = 'https'; Port = 443; HostHeader = $HostName }
if (-not (Get-WebBinding @https)) { New-WebBinding @https -SslFlags 1 }
(Get-WebBinding @https).AddSslCertificate($Thumbprint, 'My')

# Without what follows "?" or the previous page: they can hold password links.
Set-ItemProperty "IIS:\Sites\$SiteName" -Name logFile.logExtFileFlags `
    -Value 'Date,Time,ClientIP,Method,UriStem,HttpStatus,HttpSubStatus,Win32Status,TimeTaken'

Start-Website -Name $SiteName
Write-Output "$SiteName is at https://$HostName"
