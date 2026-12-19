param(
    [switch]$SkipBuild,
    [switch]$StartDaemon
)

$ErrorActionPreference = "Stop"

$repoRoot = Split-Path -Parent $PSScriptRoot
$dotnet = "C:\Program Files\dotnet\dotnet.exe"
if (-not (Test-Path $dotnet)) { $dotnet = "dotnet" }

$pluginTarget = Join-Path $env:USERPROFILE ".gemini\config\plugins\windfall"
$daemonBinTarget = Join-Path $pluginTarget "bin\daemon"
$mcpBinTarget = Join-Path $pluginTarget "bin\mcp"

if (-not $SkipBuild) {
    Write-Host "Building Windfall (Release)..." -ForegroundColor Cyan
    & $dotnet build (Join-Path $repoRoot "Windfall.sln") -c Release -m:1 -nr:false
    if ($LASTEXITCODE -ne 0) { throw "dotnet build failed." }
}

# Stop running Windfall.Daemon cleanly before swapping daemon binaries
$runningDaemon = Get-Process -Name "Windfall.Daemon" -ErrorAction SilentlyContinue
if ($runningDaemon) {
    Write-Host "Stopping running Windfall.Daemon..." -ForegroundColor Yellow
    $runningDaemon | Stop-Process -Force
    Start-Sleep -Milliseconds 400
}

Write-Host "Installing global Antigravity plugin to $pluginTarget ..." -ForegroundColor Cyan
New-Item -ItemType Directory -Force -Path $pluginTarget | Out-Null
New-Item -ItemType Directory -Force -Path $daemonBinTarget | Out-Null
New-Item -ItemType Directory -Force -Path $mcpBinTarget | Out-Null

# Left behind by an earlier update; those still in use stay until next time.
Get-ChildItem -Path (Join-Path $pluginTarget "bin") -Recurse -File -Filter "*.old" -ErrorAction SilentlyContinue | Remove-Item -Force -ErrorAction SilentlyContinue

# Parts of earlier versions. Windfall now talks to the assistant itself and shows the answer, so nothing needs to run when Antigravity stops.
foreach ($gone in @("hooks.json", "hooks\on-stop-hud.mjs")) {
    $path = Join-Path $pluginTarget $gone
    if (Test-Path $path) { Remove-Item -Force $path }
}
$hooks = Join-Path $pluginTarget "hooks"
if ((Test-Path $hooks) -and -not (Get-ChildItem -Force $hooks)) { Remove-Item -Force $hooks }

Copy-Item -Recurse -Force (Join-Path $repoRoot "plugin\*") $pluginTarget

function Copy-DirBestEffort([string]$SourceDir, [string]$DestDir) {
    Get-ChildItem -Path $SourceDir -Recurse | ForEach-Object {
        $source = $_.FullName
        $rel = $_.FullName.Substring($SourceDir.Length).TrimStart('\')
        $dest = Join-Path $DestDir $rel
        if ($_.PSIsContainer) {
            New-Item -ItemType Directory -Force -Path $dest | Out-Null
        } else {
            try {
                Copy-Item -Force $_.FullName $dest
            } catch {
                # A file in use cannot be overwritten, but it can be moved aside: what is running keeps the old one, the next start gets the new one.
                Move-Item -Force $dest "$dest.$([DateTime]::UtcNow.Ticks).old"
                Copy-Item -Force $source $dest
                Write-Host "  (in use, replaced at next start: $rel)" -ForegroundColor DarkGray
            }
        }
    }
}

# Isolated folders prevent active MCP host from locking Windfall.Daemon's DLLs!
Copy-DirBestEffort (Join-Path $repoRoot "src\Windfall.Daemon\bin\Release\net9.0-windows") $daemonBinTarget
Copy-DirBestEffort (Join-Path $repoRoot "src\Windfall.Mcp\bin\Release\net9.0") $mcpBinTarget

# Patch absolute executable paths (UTF-8 WITHOUT BOM for Go JSON parsers)
$utf8NoBom = New-Object System.Text.UTF8Encoding($false)
$escapedDaemonBin = $daemonBinTarget.Replace("\", "/")
$escapedMcpBin = $mcpBinTarget.Replace("\", "/")

foreach ($rel in @("mcp_config.json", "sidecars\voice-overlay\sidecar.json")) {
    $filePath = Join-Path $pluginTarget $rel
    $content = [System.IO.File]::ReadAllText($filePath)
    $content = $content.Replace("__WINDFALL_DAEMON_BIN__", $escapedDaemonBin)
    $content = $content.Replace("__WINDFALL_MCP_BIN__", $escapedMcpBin)
    [System.IO.File]::WriteAllText($filePath, $content, $utf8NoBom)
}

Write-Host "Windfall is installed in $pluginTarget" -ForegroundColor Green

if ($StartDaemon) {
    $daemonExe = Join-Path $daemonBinTarget "Windfall.Daemon.exe"
    Write-Host "Launching Windfall.Daemon.exe..." -ForegroundColor Cyan
    $psi = New-Object System.Diagnostics.ProcessStartInfo
    $psi.FileName = $daemonExe
    $psi.WorkingDirectory = $daemonBinTarget
    $psi.UseShellExecute = $false
    [System.Diagnostics.Process]::Start($psi) | Out-Null
}
