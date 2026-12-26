<#
.SYNOPSIS
Makes the file that is sent to the Microsoft Store: out\Windfall.msix. Microsoft signs it.
.DESCRIPTION
Run scripts\pack.ps1 first: it takes the program from there. Needs the Windows SDK, for makeappx.exe.
.PARAMETER Name
What Partner Center calls the app, under Product identity. Without it the file is one to try on a computer of one's own, after signing it.
.PARAMETER Publisher
The publisher from the same page.
.PARAMETER MakeAppx
Where makeappx.exe is, when it is not among the programs of the Windows SDK.
#>
param(
    [string]$Out = (Join-Path (Split-Path -Parent $PSScriptRoot) "out"),
    [string]$Name = "LinkoInsight.Windfall",
    [string]$Publisher = "CN=Trial",
    [string]$MakeAppx
)

$ErrorActionPreference = "Stop"
$root = Split-Path -Parent $PSScriptRoot
$program = Join-Path $Out "program"
if (-not (Test-Path (Join-Path $program "Windfall.exe"))) { throw "There is no program in $program. Run scripts\pack.ps1 first." }
if (-not $MakeAppx) {
    $MakeAppx = Get-ChildItem "${env:ProgramFiles(x86)}\Windows Kits\10\bin\10.*\x64\makeappx.exe" -ErrorAction SilentlyContinue | Sort-Object { [version]$_.Directory.Parent.Name } | Select-Object -Last 1 -ExpandProperty FullName
    if (-not $MakeAppx) { throw "makeappx.exe was not found. It comes with the Windows SDK." }
}
[xml]$props = Get-Content (Join-Path $root "Directory.Build.props")

$pack = Join-Path $Out "store"
if (Test-Path $pack) { Remove-Item -Recurse -Force $pack }
Copy-Item $program $pack -Recurse
New-Item -ItemType Directory (Join-Path $pack "Store") | Out-Null
Copy-Item (Join-Path $root "store\*.png") (Join-Path $pack "Store")
$escape = { param($text) [Security.SecurityElement]::Escape($text) }
$manifest = [IO.File]::ReadAllText((Join-Path $root "store\AppxManifest.xml")).Replace("@NAME@", (& $escape $Name)).Replace("@PUBLISHER@", (& $escape $Publisher)).Replace("@VERSION@", $props.Project.PropertyGroup.Version)
[IO.File]::WriteAllText((Join-Path $pack "AppxManifest.xml"), $manifest)

$file = Join-Path $Out "Windfall.msix"
& $MakeAppx pack /o /h SHA256 /d $pack /p $file | Select-Object -Last 1
if ($LASTEXITCODE -ne 0) { throw "The package could not be made." }
Remove-Item -Recurse -Force $pack
Write-Host "$file ($([Math]::Round((Get-Item $file).Length / 1MB)) MB)"
