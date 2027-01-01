# Waits for commands and runs each in a room of its own. No double quotes in here: it is passed on a command line.
$ErrorActionPreference = 'Stop'
[Threading.Thread]::CurrentThread.CurrentUICulture = [Globalization.CultureInfo]'en-US'
$u = New-Object Text.UTF8Encoding $false
[Console]::InputEncoding = $u
[Console]::OutputEncoding = $u
$ask = New-Object IO.Pipes.NamedPipeClientStream '.', $pipe, 'In'
$ask.Connect(9000)
$r = New-Object IO.BinaryReader $ask, $u
$raw = [Console]::OpenStandardOutput()
$z = [string][char]0
$mark = $z + $pipe
function Tell($s) { $b = $u.GetBytes($mark + $s + $z); $raw.Write($b, 0, $b.Length) }

$iss = [Management.Automation.Runspaces.InitialSessionState]::CreateDefault()
$iss.ApartmentState = 'STA'
$iss.ThreadOptions = 'ReuseThread'
$is = 'Management.Automation.Runspaces.SessionState'
foreach ($v in @(@('ProgressPreference', 'SilentlyContinue'), @('OutputEncoding', $u))) { $iss.Variables.Add((New-Object ($is + 'VariableEntry') $v[0], $v[1], '')) }
# The name matters: what comes just before an Out-Default is not caught by PowerShell but writes for itself. So its bytes come as they are, in
# their order; what it says as an error ends no script; and a program with windows is not waited for.
# Texts go on as they are, one piece for each; everything else as PowerShell would show it. An error is told in one line and where it was.
$iss.Commands.Add((New-Object ($is + 'FunctionEntry') 'Out-Default', {
  begin { $f = $null; $g = if ($args.Count -and $args[0] -is [Array]) { $args[0] } else { [AppDomain]::CurrentDomain.GetData('wf-out') }; $raw = $g[0]; $u = $g[1]; $t = $g[2] + 't'; $z = [string][char]0 }
  process {
    $o = $_
    if ($null -eq $o) { return }
    $k = $t
    if ($o -is [string]) { $s = $o }
    elseif ($o -is [Management.Automation.ErrorRecord]) {
      if ($o.FullyQualifiedErrorId -like 'NativeCommandError*') { $s = [string]$o.Exception.Message }
      else {
        $k = $g[2] + 'e'
        $s = 'error: ' + $o
        $i = $o.InvocationInfo
        if ($g[3] -and $i -and $i.ScriptLineNumber -and $i.Line) { $s += ' (line ' + $i.ScriptLineNumber + ': ' + $i.Line.Trim() + ')' }
      }
    }
    elseif ($o -is [Management.Automation.WarningRecord]) { $s = 'warning: ' + $o }
    elseif ($o -is [Management.Automation.InformationRecord]) { $s = [string]$o; if ($o.MessageData.NoNewLine) { $k = $g[2] + 'n' } }
    elseif ($o -is [Management.Automation.VerboseRecord] -or $o -is [Management.Automation.DebugRecord] -or $o -is [ValueType] -and $o.GetType().IsPrimitive) { $s = [string]$o }
    else {
      if (!$f) { $f = { Microsoft.PowerShell.Utility\Out-String -Stream -Width 400 }.GetSteppablePipeline(); $f.Begin($true) }
      foreach ($x in $f.Process($o)) { $b = $u.GetBytes($g[2] + 'o' + $x + $z); $raw.Write($b, 0, $b.Length) }
      return
    }
    if ($f) { foreach ($x in $f.End()) { $b = $u.GetBytes($g[2] + 'o' + $x + $z); $raw.Write($b, 0, $b.Length) }; $f.Dispose(); $f = $null }
    if ($s.IndexOf([char]0) -ge 0) { $s = $s.Replace($z, '') }
    $b = $u.GetBytes($k + $s + $z)
    $raw.Write($b, 0, $b.Length)
  }
  end { if ($f) { foreach ($x in $f.End()) { $b = $u.GetBytes($g[2] + 'o' + $x + $z); $raw.Write($b, 0, $b.Length) }; $f.Dispose() } }
}.ToString()))
$iss.Commands.Add((New-Object ($is + 'FunctionEntry') 'Out-Host', '[CmdletBinding()] param([Parameter(ValueFromPipeline = $true)]$InputObject, [switch]$Paging) begin { $f = { Out-Default }.GetSteppablePipeline(); $f.Begin($true) } process { [void]$f.Process($InputObject) } end { [void]$f.End() }'))
$iss.Commands.Add((New-Object ($is + 'FunctionEntry') 'Clear-Host', ''))
$types = [Management.Automation.Runspaces.PipelineResultTypes]

# One is always made ready ahead, beside what is going on, and the parts that everybody needs are fetched into it.
$maker = [PowerShell]::Create()
[void]$maker.AddScript({
  param($iss)
  $n = [Management.Automation.Runspaces.RunspaceFactory]::CreateRunspace($iss)
  $n.Open()
  $p = [PowerShell]::Create()
  $p.Runspace = $n
  [void]$p.AddScript('param($to) ''x'', (Get-Item . | Select-Object Name) | Out-Default $to', $true).AddArgument(@([IO.Stream]::Null, (New-Object Text.UTF8Encoding $false), '', $false))
  [void]$p.Invoke()
  $p.Dispose()
  $n
}).AddArgument($iss)
$making = $maker.BeginInvoke()
# What has come into this PowerShell for good and is no file of Windows.
function Get-Strange { $n = 0; foreach ($a in [AppDomain]::CurrentDomain.GetAssemblies()) { if ($a.IsDynamic -or !$a.Location) { $n++ } } $n }
[void]$making.AsyncWaitHandle.WaitOne()
$env0 = [Environment]::GetEnvironmentVariables('Process')
$home0 = [Environment]::CurrentDirectory
$net0 = [Net.ServicePointManager]::SecurityProtocol
$strange0 = Get-Strange
$count = [AppDomain]::CurrentDomain.GetAssemblies().Length
$lf = [string][char]10
Tell 'r'

while ($true) {
  try { $line = $r.ReadString() } catch { break }
  $folder = $r.ReadString(); $path = $r.ReadString(); $isGiven = $r.ReadBoolean(); $given = $r.ReadString()
  $n = $null; $file = $null; $p = $null
  $room = $maker.EndInvoke($making)[0]
  $making = $null
  try {
    $env:Path = $path
    try { [Environment]::CurrentDirectory = $folder } catch { }
    [void]$room.SessionStateProxy.Path.SetLocation([Management.Automation.WildcardPattern]::Escape($folder))
    $first = ''
    if ($isGiven -or $line -match '\bexit\b') {
      $k = $null; $e = $null
      $tree = [Management.Automation.Language.Parser]::ParseInput($line, [ref]$k, [ref]$e)
      # What is given goes to the first program, unless the line takes it itself.
      if ($isGiven -and $line -notmatch '\$input\b') { $s = @($tree.EndBlock.Statements)[0]; if ($s -is [Management.Automation.Language.PipelineAst] -and $s.PipelineElements[0] -is [Management.Automation.Language.CommandAst]) { $first = '$input | ' } }
      # Only a file of its own can say with which number it ends.
      if (!$e.Count -and $tree.Find({ $args[0] -is [Management.Automation.Language.ExitStatementAst] }, $true)) {
        $file = [IO.Path]::Combine([IO.Path]::GetTempPath(), 'wf-' + [Guid]::NewGuid().ToString('N') + '.ps1')
        [IO.File]::WriteAllText($file, $first + $line, (New-Object Text.UTF8Encoding $true))
      }
    }
    $p = [PowerShell]::Create()
    $p.Runspace = $room
    if ($file) { $do = '& ''' + $file.Replace('''', '''''') + ''''; if ($isGiven) { $do = '$input | ' + $do } } else { $do = $first + $line }
    $many = $line.Trim().Contains($lf)
    [AppDomain]::CurrentDomain.SetData('wf-out', @($raw, $u, $mark, $many))
    [void]$p.AddScript($do, $false)
    foreach ($s in 'Warning', 'Information', 'Verbose', 'Debug') { $p.Commands.Commands[0].MergeMyResults($types::$s, $types::Output) }
    [void]$p.AddCommand('Out-Default', $true)
    $p.Commands.Commands[1].MergeUnclaimedPreviousCommandResults = $types::Error -bor $types::Output
    $in = New-Object 'Management.Automation.PSDataCollection[psobject]'
    if ($isGiven) { $in.Add($given) }
    $in.Complete()
    $h = $p.BeginInvoke($in)
    # The next room is made beside it, but not in the way of what is over at once.
    if (!$h.AsyncWaitHandle.WaitOne(40)) { $making = $maker.BeginInvoke() }
    try { [void]$p.EndInvoke($h) } catch {
      $x = $_.Exception
      while ($x.InnerException -and $x -isnot [Management.Automation.RuntimeException]) { $x = $x.InnerException }
      if ($x -is [Management.Automation.MethodInvocationException] -and $x.InnerException) { $x = $x.InnerException }
      $s = if ($x -is [Management.Automation.ActionPreferenceStopException] -and $x.ErrorRecord) { [string]$x.ErrorRecord } else { $x.Message }
      $i = if ($x.ErrorRecord) { $x.ErrorRecord.InvocationInfo }
      if ($many -and $i -and $i.ScriptLineNumber -and $i.Line) { $s += ' (line ' + $i.ScriptLineNumber + ': ' + $i.Line.Trim() + ')' }
      Tell ('eerror: ' + $s.Replace($z, ''))
    }
    $n = $room.SessionStateProxy.GetVariable('LASTEXITCODE')
  } catch { Tell ('eerror: ' + $_.Exception.Message) }
  $s = 0
  $k = [AppDomain]::CurrentDomain.GetAssemblies().Length
  if ($k -ne $count) { $count = $k; if ((Get-Strange) -gt $strange0) { $s = 1 } }
  # Before anybody is told that it is over: whoever has that done may want to move the folder or remove it.
  [Environment]::CurrentDirectory = $home0
  Tell ('d' + $n + ' ' + [int][bool]$file + ' ' + $s)

  # Nothing of it may be found by the next.
  if ($p) { $p.Dispose() }
  $room.Dispose()
  if ($file) { try { [IO.File]::Delete($file) } catch { } }
  $now = [Environment]::GetEnvironmentVariables('Process')
  foreach ($k in @($now.Keys)) { if (!$env0.ContainsKey($k)) { [Environment]::SetEnvironmentVariable($k, $null) } }
  foreach ($k in $env0.Keys) { if ($env0[$k] -cne $now[$k]) { [Environment]::SetEnvironmentVariable($k, $env0[$k]) } }
  if ([Console]::OutputEncoding.CodePage -ne 65001) { [Console]::OutputEncoding = $u }
  if ([Console]::InputEncoding.CodePage -ne 65001) { [Console]::InputEncoding = $u }
  if ([Net.ServicePointManager]::SecurityProtocol -ne $net0) { [Net.ServicePointManager]::SecurityProtocol = $net0 }
  if (!$making) { $making = $maker.BeginInvoke() }
  Tell 'r'
}
