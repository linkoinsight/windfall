<#
.SYNOPSIS
Makes the one file that installs Windfall: out\Windfall-Setup.exe. Nothing else has to be on the computer it is run on.
.DESCRIPTION
Needs the .NET 10 SDK. The tool that makes the file (Velopack's vpk, the same version as in Windfall.Daemon.csproj) is fetched the first time.
Code signing is passed straight to `vpk pack` (per https://docs.velopack.io/packaging/signing) so Velopack signs Windfall.exe, Windfall.Mcp.exe,
Update.exe, and Setup.exe at the right stages during packing without disturbing the finished installer.
.PARAMETER Since
Where Windfall is published. The version there is fetched first, so that those who have it only need what has changed.
.PARAMETER Install
Runs the installer afterwards.
.PARAMETER SignTemplate
Custom signing command template passed to `vpk pack --signTemplate` where `{{file}}` is substituted with each file to sign.
.PARAMETER SignParams
Parameters passed to `vpk pack --signParams` (for Windows `signtool.exe`, without the leading `sign` verb).
.PARAMETER AzureTrustedSignFile
Path to an Azure Artifact Signing (formerly Trusted Signing) `metadata.json` file passed to `vpk pack --azureTrustedSignFile`.
.PARAMETER SignExclude
Optional regex passed to `vpk pack --signExclude` to skip matching files during signing.
.PARAMETER SignParallel
Optional file count per signing invocation passed to `vpk pack --signParallel` (Velopack default: 10; use 1 for single-file signers).
#>
param(
    [string]$Out = (Join-Path (Split-Path -Parent $PSScriptRoot) "out"),
    [string]$Since,
    [switch]$Install,
    [string]$SignTemplate,
    [string]$SignParams,
    [string]$AzureTrustedSignFile,
    [string]$SignExclude,
    [int]$SignParallel = 0
)

$ErrorActionPreference = "Stop"

$signingModes = @($SignTemplate, $SignParams, $AzureTrustedSignFile) | Where-Object { -not [string]::IsNullOrWhiteSpace($_) }
if ($signingModes.Count -gt 1) {
    throw "Specify at most one of -SignTemplate, -SignParams, or -AzureTrustedSignFile."
}
if ($AzureTrustedSignFile -and -not (Test-Path $AzureTrustedSignFile)) {
    throw "Azure Trusted Signing metadata file not found: $AzureTrustedSignFile"
}

$root = Split-Path -Parent $PSScriptRoot
. (Join-Path $PSScriptRoot "find-dotnet.ps1")
$dotnet = Find-Dotnet

[xml]$props = Get-Content (Join-Path $root "Directory.Build.props")
$version = $props.Project.PropertyGroup.Version
[xml]$daemon = Get-Content (Join-Path $root "src\Windfall.Daemon\Windfall.Daemon.csproj")
$velopack = ($daemon.Project.ItemGroup.PackageReference | Where-Object { $_.Include -eq "Velopack" }).Version

# What was made the last time. The same version cannot be made twice beside it.
$program = Join-Path $Out "program"
foreach ($made in $program, (Join-Path $Out "release")) { if (Test-Path $made) { Remove-Item -Recurse -Force $made } }

# The window's own runtime is the larger one, so it goes last: what both have then comes from the one that needs more.
foreach ($project in "Windfall.Mcp", "Windfall.Daemon") {
    & $dotnet publish (Join-Path $root "src\$project") -c Release -r win-x64 --self-contained -o $program -p:PublishReadyToRun=true -p:SatelliteResourceLanguages=en -p:DebugType=none --nologo -v quiet
    if ($LASTEXITCODE -ne 0) { throw "$project could not be built." }
}
Copy-Item (Join-Path $root "LICENSE") $program

$tools = Join-Path $Out "tools"
$vpk = Join-Path $tools "vpk.exe"
if (-not (Test-Path $vpk)) {
    & $dotnet tool install vpk --tool-path $tools --version $velopack
    if ($LASTEXITCODE -ne 0) { throw "Velopack's tool could not be fetched." }
}
$env:DOTNET_ROLL_FORWARD = "Major"
$env:DOTNET_ROOT = Split-Path -Parent $dotnet
if ($Since) {
    & $vpk download github --repoUrl $Since --outputDir (Join-Path $Out "release")
    if ($LASTEXITCODE -ne 0) { Write-Host "There is no earlier version to start from, so the update will be a whole one." }
    # One that is published already can still be tried out, only not as a step up from itself.
    if (Test-Path (Join-Path $Out "release\Windfall.Desktop-$version-full.nupkg")) { Remove-Item -Recurse -Force (Join-Path $Out "release") }
}

# The name is not "Windfall": that is the folder where the settings are, and the installer empties its own folder.
$packArgs = @(
    "pack",
    "--packId", "Windfall.Desktop",
    "--packVersion", $version,
    "--packDir", $program,
    "--mainExe", "Windfall.exe",
    "--packTitle", "Windfall",
    "--packAuthors", "Windfall",
    "--icon", (Join-Path $root "src\Windfall.Daemon\Assets\windfall.ico"),
    "--shortcuts", "StartMenuRoot",
    "--noPortable",
    "--outputDir", (Join-Path $Out "release")
)
if ($SignTemplate) { $packArgs += @("--signTemplate", $SignTemplate) }
if ($SignParams) { $packArgs += @("--signParams", $SignParams) }
if ($AzureTrustedSignFile) { $packArgs += @("--azureTrustedSignFile", (Resolve-Path $AzureTrustedSignFile).Path) }
if ($SignExclude) { $packArgs += @("--signExclude", $SignExclude) }
if ($SignParallel -gt 0) { $packArgs += @("--signParallel", "$SignParallel") }

& $vpk @packArgs
if ($LASTEXITCODE -ne 0) { throw "The installer could not be made." }

Copy-Item (Join-Path $Out "release\Windfall.Desktop-win-Setup.exe") (Join-Path $Out "Windfall-Setup.exe")
Write-Host "Windfall $version is in $(Join-Path $Out 'Windfall-Setup.exe')"
if ($Install) { Start-Process (Join-Path $Out "Windfall-Setup.exe") }
