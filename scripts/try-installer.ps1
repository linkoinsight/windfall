<#
.SYNOPSIS
Installs Windfall the way a user does, sees that it starts, and takes it away again. For a computer without Windfall, such as GitHub's or Windows Sandbox.
#>
param([string]$Setup = (Join-Path (Split-Path -Parent $PSScriptRoot) "out\Windfall-Setup.exe"))

$ErrorActionPreference = "Stop"
$home_ = Join-Path $env:LOCALAPPDATA "Windfall.Desktop"
$program = Join-Path $home_ "current\Windfall.exe"
$run = "HKCU:\Software\Microsoft\Windows\CurrentVersion\Run"
if ((Test-Path $home_) -or (Get-Process Windfall, Windfall.Daemon -ErrorAction SilentlyContinue)) { throw "Windfall is already on this computer. This would take it away." }

function Check([string]$What, [bool]$Holds) {
    if (-not $Holds) { throw "Not so: $What" }
    Write-Host "  $What"
}

Write-Host "Installing"
$watch = [Diagnostics.Stopwatch]::StartNew()
$installer = Start-Process $Setup -ArgumentList "--silent" -PassThru
if (-not $installer.WaitForExit(180000)) { throw "The installer did not finish." }
Check "It finished in $([int]$watch.Elapsed.TotalSeconds) seconds without an error" ($installer.ExitCode -eq 0)
Check "The program is there" (Test-Path $program)
Check "It starts with Windows, without showing itself" ((Get-ItemProperty $run).Windfall -eq "`"$program`" --quietly")
Check "It is in the Start menu" (Test-Path (Join-Path $env:APPDATA "Microsoft\Windows\Start Menu\Programs\Windfall.lnk"))
Check "It is among the installed apps" ((Get-ChildItem HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall | Get-ItemProperty).DisplayName -contains "Windfall")
Check "Antigravity's plugin came along" (Test-Path (Join-Path $home_ "current\plugin\plugin.json"))

Write-Host "Starting"
Get-Process Windfall -ErrorAction SilentlyContinue | Stop-Process -Force
$running = Start-Process $program -ArgumentList "--quietly" -PassThru
Start-Sleep -Seconds 8
Check "It is running" (-not $running.HasExited)

# The way an assistant reaches it: one line in, one line out.
$start = [Diagnostics.ProcessStartInfo]::new((Join-Path $home_ "current\Windfall.Mcp.exe"))
$start.RedirectStandardInput = $start.RedirectStandardOutput = $true
$start.UseShellExecute = $false
$tools = [Diagnostics.Process]::Start($start)
$tools.StandardInput.WriteLine('{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-06-18","capabilities":{},"clientInfo":{"name":"try","version":"1"}}}')
$hello = $tools.StandardOutput.ReadLineAsync()
Check "Assistants can reach its tools" ($hello.Wait(15000) -and $hello.Result -match '"serverInfo"')
function Ask([string]$Tool, [string]$With = "{}") {
    $tools.StandardInput.WriteLine("{`"jsonrpc`":`"2.0`",`"id`":2,`"method`":`"tools/call`",`"params`":{`"name`":`"$Tool`",`"arguments`":$With}}")
    $answer = $tools.StandardOutput.ReadLineAsync()
    if (-not $answer.Wait(30000)) { throw "$Tool gave no answer." }
    $whole = if ($answer.Result) { $answer.Result | ConvertFrom-Json }
    $said = $whole.result
    if (-not $said) { throw "$Tool went wrong: $(if ($whole) { $whole.error.message } else { 'the program for the tools has stopped' })" }
    if ($said.isError) { throw "$Tool went wrong: $($said.content[0].text)" }
    $said.content
}
Check "And Windfall itself answers" ((Ask "desktop_safety_status").text -match '"mode"')

# What an assistant sees with. Each of these goes through both programs, as it does for the user.
$other = Start-Process charmap.exe -PassThru
try {
    for ($i = 0; $i -lt 40 -and $other.MainWindowHandle -eq 0; $i++) { Start-Sleep -Milliseconds 250; $other.Refresh() }
    $window = $other.MainWindowHandle
    Check "There is a window to look at" ($window -ne 0)
    Start-Sleep -Milliseconds 700
    Check "It sees which windows are open" ((Ask "desktop_list_windows").text -match "`"handle`":$window\b")
    Check "It knows what is going on" ((Ask "desktop_get_world" '{"forceRefresh":true}').text -match "windowHandle=$window\b")
    Check "It can read a window" ((Ask "desktop_inspect" "{`"windowHandle`":$window,`"maxDepth`":20,`"includeText`":true}").text -match '\[\d+\] Button')
    Check "It can take a picture of one" ((Ask "desktop_screenshot" "{`"windowHandle`":$window,`"skipIfUnchanged`":false}").type -contains "image")
    Check "It can do something" ((Ask "desktop_act_batch" '{"steps":[{"kind":"WaitMs","timeoutMs":50}]}').text -match '"succeeded":true')
}
finally { Stop-Process $other -Force -ErrorAction SilentlyContinue }

# Windows' own parts, which say that they are empty when they are asked from the outside.
Add-Type -Namespace Try -Name Shell -MemberDefinition '[DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern IntPtr FindWindow(string kind, string title); [DllImport("user32.dll")] public static extern void keybd_event(byte key, byte scan, uint flags, IntPtr extra);'
function Press([byte[]]$Keys) {
    foreach ($key in $Keys) { [Try.Shell]::keybd_event($key, 0, 0, [IntPtr]::Zero) }
    [array]::Reverse($Keys)
    foreach ($key in $Keys) { [Try.Shell]::keybd_event($key, 0, 2, [IntPtr]::Zero) }
}
$bar = [Try.Shell]::FindWindow("Shell_TrayWnd", [NullString]::Value)
if ($bar -ne 0) { Check "It can read the taskbar" ((Ask "desktop_inspect" "{`"windowHandle`":$bar}").text -match '\[\d+\] Button') }
# Windows and A. Windfall itself would ask first here, since everything on GitHub's computer runs as administrator.
Press 0x5B, 0x41
Start-Sleep -Seconds 3
$quick = (Ask "desktop_inspect" '{"includeText":true}').text
if ($quick -match 'proc=ShellHost') {
    Check "It can read Quick Settings" ($quick -match '\[\d+\] (Button|Slider|ListItem)')
    Press 0x1B
}
else { Write-Host "  (Quick Settings did not open here: $(($quick -split "`n")[0]))" }

# And a web page, in a browser that has just been opened and has never been read. The first answer has to hold the page.
$edge = Join-Path ${env:ProgramFiles(x86)} "Microsoft/Edge/Application/msedge.exe"
$folder = Join-Path ([IO.Path]::GetTempPath()) "windfall-try-$PID"
New-Item -ItemType Directory $folder | Out-Null
try {
    $file = Join-Path $folder "page.html"
    Set-Content $file '<!doctype html><title>Windfall try</title><h1>Bakery</h1><p>Baked today</p><button>Buy a loaf</button>'
    Start-Process $edge -ArgumentList "--user-data-dir=`"$(Join-Path $folder 'profile')`"", "--no-first-run", "--no-default-browser-check", "`"$file`""
    $page = $null
    for ($i = 0; $i -lt 60 -and -not $page; $i++) {
        Start-Sleep -Milliseconds 500
        $page = (Ask "desktop_list_windows").text | ConvertFrom-Json | ForEach-Object { $_ } | Where-Object title -like "Windfall try*" | Select-Object -First 1
    }
    Check "A browser with a page is open" ($null -ne $page)
    $read = (Ask "desktop_inspect" "{`"windowHandle`":$($page.handle),`"includeText`":true}").text
    Check "It can read the page the first time it looks" ($read -match 'Buy a loaf' -and $read -match 'Baked today')
}
finally {
    Get-CimInstance Win32_Process -Filter "Name='msedge.exe'" | Where-Object CommandLine -like "*windfall-try-$PID*" | ForEach-Object { Stop-Process -Id $_.ProcessId -Force -ErrorAction SilentlyContinue }
}
$tools.StandardInput.Close()
if (-not $tools.WaitForExit(5000)) { $tools.Kill() }

Write-Host "Taking it away"
$remover = Start-Process (Join-Path $home_ "Update.exe") -ArgumentList "uninstall", "--silent" -PassThru
if (-not $remover.WaitForExit(90000)) { throw "It was not taken away in time." }
Start-Sleep -Seconds 3
Check "The program is gone" (-not (Test-Path $program))
Check "It does not start with Windows any more" ($null -eq (Get-ItemProperty $run).Windfall)
Check "It is not running" ($null -eq (Get-Process Windfall -ErrorAction SilentlyContinue))
Write-Host "All of it works."
