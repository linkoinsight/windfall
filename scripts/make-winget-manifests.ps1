<#
.SYNOPSIS
Generates the three Microsoft winget-pkgs manifest files (schema 1.28.0) for a Windfall release.
.DESCRIPTION
Reads the version from Directory.Build.props unless -Version is given, hashes out\Windfall-Setup.exe unless -Sha256 is given,
and writes the manifests to <Out>\manifests\l\LinkoInsight\Windfall\<version>\ ready for validation with `winget validate`
or submission to microsoft/winget-pkgs.
#>
param(
    [string]$Version,
    [string]$Setup,
    [string]$Sha256,
    [string]$ReleaseDate = (Get-Date -Format "yyyy-MM-dd"),
    [string]$Out
)

$ErrorActionPreference = "Stop"
$root = Split-Path -Parent $PSScriptRoot

if (-not $Version) {
    [xml]$props = Get-Content (Join-Path $root "Directory.Build.props")
    $Version = $props.Project.PropertyGroup.Version.Trim()
}
if (-not $Version -or $Version -notmatch '^\d+\.\d+\.\d+(?:[-.][0-9A-Za-z]+)*$') {
    throw "Invalid version '$Version'."
}

if (-not $Sha256) {
    if (-not $Setup) { $Setup = Join-Path $root "out\Windfall-Setup.exe" }
    if (-not (Test-Path $Setup)) { throw "Installer not found at '$Setup'. Build it first or pass -Sha256." }
    # Compute SHA-256 with .NET directly so it works even when Windows PowerShell 5.1 runs with a PowerShell 7 PSModulePath.
    $sha = [System.Security.Cryptography.SHA256]::Create()
    try {
        $stream = [System.IO.File]::OpenRead($Setup)
        try { $Sha256 = ([System.BitConverter]::ToString($sha.ComputeHash($stream)) -replace '-', '').ToUpperInvariant() }
        finally { $stream.Dispose() }
    }
    finally { $sha.Dispose() }
}
else {
    $Sha256 = $Sha256.Trim().ToUpperInvariant()
}
if ($Sha256 -notmatch '^[0-9A-F]{64}$') {
    throw "InstallerSha256 must be 64 hexadecimal characters, got '$Sha256'."
}

if (-not $Out) { $Out = Join-Path $root "out\winget" }
$packageId = "LinkoInsight.Windfall"
$manifestDir = Join-Path $Out "manifests\l\LinkoInsight\Windfall\$Version"
New-Item -ItemType Directory -Path $manifestDir -Force | Out-Null

$installerUrl = "https://github.com/linkoinsight/windfall/releases/download/v$Version/Windfall-Setup.exe"
$releaseNotesUrl = "https://github.com/linkoinsight/windfall/releases/tag/v$Version"

$versionYaml = @"
# yaml-language-server: `$schema=https://aka.ms/winget-manifest.version.1.28.0.schema.json
PackageIdentifier: $packageId
PackageVersion: $Version
DefaultLocale: en-US
ManifestType: version
ManifestVersion: 1.28.0
"@

$installerYaml = @"
# yaml-language-server: `$schema=https://aka.ms/winget-manifest.installer.1.28.0.schema.json
PackageIdentifier: $packageId
PackageVersion: $Version
Platform:
- Windows.Desktop
MinimumOSVersion: 10.0.22000.0
InstallerType: exe
Scope: user
InstallModes:
- interactive
- silent
- silentWithProgress
InstallerSwitches:
  Silent: --silent
  SilentWithProgress: --silent
  InstallLocation: --installto "<INSTALLPATH>"
  Log: --log "<LOGPATH>"
UpgradeBehavior: install
ProductCode: Windfall.Desktop
InstallationMetadata:
  DefaultInstallLocation: '%LocalAppData%\Windfall.Desktop'
AppsAndFeaturesEntries:
- DisplayName: Windfall
  Publisher: Windfall
  ProductCode: Windfall.Desktop
ReleaseDate: $ReleaseDate
Installers:
- Architecture: x64
  InstallerUrl: $installerUrl
  InstallerSha256: $Sha256
ManifestType: installer
ManifestVersion: 1.28.0
"@

$localeYaml = @"
# yaml-language-server: `$schema=https://aka.ms/winget-manifest.defaultLocale.1.28.0.schema.json
PackageIdentifier: $packageId
PackageVersion: $Version
PackageLocale: en-US
Publisher: LinkoInsight
PublisherUrl: https://github.com/linkoinsight
PublisherSupportUrl: https://github.com/linkoinsight/windfall/issues
PackageName: Windfall
PackageUrl: https://github.com/linkoinsight/windfall
License: MIT
LicenseUrl: https://github.com/linkoinsight/windfall/blob/main/LICENSE
Copyright: Copyright (c) 2026 Windfall Contributors
ShortDescription: An assistant for Windows 11 that does what you ask on your PC, and runs on the AI you already have.
Description: >-
  Say or type what you want, and Windfall opens, clicks, types and builds on your PC. Speech is recognized
  on the computer itself, in 25 European languages. It works through the AI you already have: Claude Code,
  Codex, Antigravity, GitHub Copilot, Cursor or another, signed in by you. Everyday commands work without one.
  Password fields and private windows are left alone, and it asks before it sends, pays or deletes something.
Moniker: windfall
Tags:
- voice
- assistant
- automation
- speech-to-text
- offline
- mcp
- acp
ReleaseNotesUrl: $releaseNotesUrl
ManifestType: defaultLocale
ManifestVersion: 1.28.0
"@

# winget-pkgs expects UTF-8 without BOM and LF line endings.
$utf8 = New-Object System.Text.UTF8Encoding($false)
$files = @{
    "$packageId.yaml" = $versionYaml
    "$packageId.installer.yaml" = $installerYaml
    "$packageId.locale.en-US.yaml" = $localeYaml
}
foreach ($entry in $files.GetEnumerator()) {
    $normalized = ($entry.Value -replace "`r`n", "`n").TrimEnd("`n") + "`n"
    [System.IO.File]::WriteAllText((Join-Path $manifestDir $entry.Key), $normalized, $utf8)
}

Write-Host "Wrote winget manifests for $packageId $Version to $manifestDir"
