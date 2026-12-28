<#
.SYNOPSIS
Makes the file that is sent to the Microsoft Store: out\Windfall.msix. Microsoft signs it. The name and the publisher are the ones Partner Center has under Product identity.
.DESCRIPTION
Run scripts\pack.ps1 first: it takes the program from there. Needs the Windows SDK, for makeappx.exe and makepri.exe.
.PARAMETER Name
What Partner Center calls the app.
.PARAMETER Publisher
Who signs it. To try the file on a computer of one's own, give the name in one's own certificate, such as CN=Trial, and sign it.
.PARAMETER PublisherName
The name people see. The Store refuses a package where it is not written in the very same way.
.PARAMETER Sdk
The folder with the two programs, when they are not where the Windows SDK puts them.
#>
param(
    [string]$Out = (Join-Path (Split-Path -Parent $PSScriptRoot) "out"),
    [string]$Name,
    [string]$Publisher,
    [string]$PublisherName,
    [string]$Sdk
)

$ErrorActionPreference = "Stop"
if (-not $Name) { $Name = "UseWindfall.Windfall" }
if (-not $Publisher) { $Publisher = "CN=F46DB38B-4517-4610-B89B-6860FB63634B" }
if (-not $PublisherName) { $PublisherName = "UseWindfall" }
$root = Split-Path -Parent $PSScriptRoot
$program = Join-Path $Out "program"
if (-not (Test-Path (Join-Path $program "Windfall.exe"))) { throw "There is no program in $program. Run scripts\pack.ps1 first." }
if (-not $Sdk) {
    $Sdk = Get-ChildItem "${env:ProgramFiles(x86)}\Windows Kits\10\bin\10.*\x64\makeappx.exe" -ErrorAction SilentlyContinue | Sort-Object { [version]$_.Directory.Parent.Name } | Select-Object -Last 1 -ExpandProperty DirectoryName
    if (-not $Sdk) { throw "The Windows SDK was not found." }
}
[xml]$props = Get-Content (Join-Path $root "Directory.Build.props")
# The Store takes no version that begins with 0, so the first number is one more there: 0.16.0 is 1.16.0 (learn.microsoft.com/windows/apps/publish/publish-your-app/msix/app-package-requirements, 27 December 2026).
$version = [version]$props.Project.PropertyGroup.Version
$version = "$($version.Major + 1).$($version.Minor).$($version.Build)"

# What the program says is only of interest when it fails.
function Run($tool, [string[]]$with) {
    $said = & (Join-Path $Sdk $tool) $with 2>&1 | Out-String
    if ($LASTEXITCODE -ne 0) { throw "$tool failed.`n$said" }
}

$pack = Join-Path $Out "store"
$icons = Join-Path $Out "store-icons"
foreach ($made in $pack, $icons) { if (Test-Path $made) { Remove-Item -Recurse -Force $made } }
Copy-Item $program $pack -Recurse
$escape = { param($text) [Security.SecurityElement]::Escape($text) }
$manifest = [IO.File]::ReadAllText((Join-Path $root "store\AppxManifest.xml")).Replace("@NAME@", (& $escape $Name)).Replace("@PUBLISHER@", (& $escape $Publisher)).Replace("@PUBLISHER_NAME@", (& $escape $PublisherName)).Replace("@VERSION@", $version)
[IO.File]::WriteAllText((Join-Path $pack "AppxManifest.xml"), $manifest)

# The sizes Windows asks for: learn.microsoft.com/windows/apps/design/iconography/app-icon-construction. "Unplated" is what the taskbar shows, without a square behind it.
Add-Type -AssemblyName System.Drawing
New-Item -ItemType Directory (Join-Path $icons "Store") | Out-Null
# The program's own icon holds a picture for each of the small sizes. The others are made from the largest, with a little air around it.
$ico = [IO.File]::ReadAllBytes((Join-Path $root "src\Windfall.Daemon\Assets\windfall.ico"))
$drawn = @{}
for ($at = 6; $at -lt 6 + 16 * [BitConverter]::ToUInt16($ico, 4); $at += 16) {
    $picture = [byte[]]::new([BitConverter]::ToInt32($ico, $at + 8))
    [Array]::Copy($ico, [BitConverter]::ToInt32($ico, $at + 12), $picture, 0, $picture.Length)
    if ($picture[0] -ne 0x89 -or $picture[1] -ne 0x50) { throw "The pictures in windfall.ico have to be PNG." }
    $drawn[$(if ($ico[$at]) { [int]$ico[$at] } else { 256 })] = $picture
}
foreach ($size in 16, 24, 32, 48, 256) { foreach ($form in "", "_altform-unplated", "_altform-lightunplated") { [IO.File]::WriteAllBytes((Join-Path $icons "Store\Square44x44Logo.targetsize-$size$form.png"), $drawn[$size]) } }
$largest = [Drawing.Image]::FromStream([IO.MemoryStream]::new($drawn[256]))
foreach ($logo in @("Square150x150Logo", 150, 100), @("Square150x150Logo", 150, 200), @("StoreLogo", 50, 100), @("StoreLogo", 50, 200), @("Square44x44Logo", 44, 100), @("Square44x44Logo", 44, 200), @("Square44x44Logo", 44, 400)) {
    $size = [int]($logo[1] * $logo[2] / 100)
    $air = [int]($size * 0.08)
    $made = [Drawing.Bitmap]::new($size, $size)
    $canvas = [Drawing.Graphics]::FromImage($made)
    $canvas.InterpolationMode = "HighQualityBicubic"
    $canvas.DrawImage($largest, $air, $air, $size - 2 * $air, $size - 2 * $air)
    $made.Save((Join-Path $icons "Store\$($logo[0]).scale-$($logo[2]).png"), [Drawing.Imaging.ImageFormat]::Png)
    $canvas.Dispose(); $made.Dispose()
}
$largest.Dispose()

$config = Join-Path $Out "store-icons.xml"
Run "makepri.exe" "createconfig", "/cf", $config, "/dq", "en-US", "/o"
Run "makepri.exe" "new", "/pr", $icons, "/cf", $config, "/mn", (Join-Path $pack "AppxManifest.xml"), "/of", (Join-Path $pack "resources.pri"), "/o"
Copy-Item (Join-Path $icons "Store") $pack -Recurse

$file = Join-Path $Out "Windfall.msix"
Run "makeappx.exe" "pack", "/o", "/h", "SHA256", "/d", $pack, "/p", $file
Remove-Item -Recurse -Force $pack, $icons, $config
Write-Host "$file ($([Math]::Round((Get-Item $file).Length / 1MB)) MB)"
