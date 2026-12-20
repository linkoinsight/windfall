<#
.SYNOPSIS
Makes the one file that installs Windfall: out\Windfall-Setup.exe. Nothing else has to be on the computer it is run on.
.DESCRIPTION
Needs the .NET 10 SDK. The tool that makes the file (Velopack's vpk, the same version as in Windfall.Daemon.csproj) is fetched the first time.
.PARAMETER Since
Where Windfall is published. The version there is fetched first, so that those who have it only need what has changed.
.PARAMETER Install
Runs the installer afterwards.
#>
param(
    [string]$Out = (Join-Path (Split-Path -Parent $PSScriptRoot) "out"),
    [string]$Since,
    [switch]$Install
)

$ErrorActionPreference = "Stop"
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
& $vpk pack --packId Windfall.Desktop --packVersion $version --packDir $program --mainExe Windfall.exe --packTitle Windfall --packAuthors Windfall --icon (Join-Path $root "src\Windfall.Daemon\Assets\windfall.ico") --shortcuts StartMenuRoot --noPortable --outputDir (Join-Path $Out "release")
if ($LASTEXITCODE -ne 0) { throw "The installer could not be made." }

Copy-Item (Join-Path $Out "release\Windfall.Desktop-win-Setup.exe") (Join-Path $Out "Windfall-Setup.exe")
Write-Host "Windfall $version is in $(Join-Path $Out 'Windfall-Setup.exe')"
if ($Install) { Start-Process (Join-Path $Out "Windfall-Setup.exe") }
