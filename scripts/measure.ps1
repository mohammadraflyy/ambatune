# Samples memory and CPU of an app's whole process tree (app + WebView2 children)
# and appends one markdown row per run.
#   -Exe <path>          launch it, wait -Warmup seconds, then sample
#   -ProcessName <name>  attach to the running process instead (set up the scenario first)
# Up to 2.1 the server subtree (ambatune-server.exe and its yt-dlp/deno runs) is left out: the
# targets were for the client tree. From 2.2 the server runs inside the app and is counted.
# Columns: working set, private working set (Task Manager's "Memory"), private bytes, CPU %.
param(
    [string]$Exe,
    [string]$ProcessName,
    [Parameter(Mandatory)][string]$Label,
    [Parameter(Mandatory)][string]$Scenario,
    [int]$Warmup = 15,
    [int]$Seconds = 30,
    [string]$Out = 'docs/analysis/v2-spike-measurements.md'
)
$ErrorActionPreference = 'Stop'

if ($Exe) {
    $root = Start-Process $Exe -PassThru
    Start-Sleep $Warmup
} elseif ($ProcessName) {
    $root = Get-Process $ProcessName | Sort-Object StartTime | Select-Object -First 1
} else {
    throw 'pass -Exe or -ProcessName'
}

function Get-Tree([int]$id) {
    $all = Get-CimInstance Win32_Process -Property ProcessId, ParentProcessId, Name
    $ids = [System.Collections.Generic.List[int]]::new()
    $ids.Add($id)
    for ($i = 0; $i -lt $ids.Count; $i++) {
        foreach ($p in $all) { if ($p.ParentProcessId -eq $ids[$i] -and $p.Name -ne 'ambatune-server.exe' -and -not $ids.Contains([int]$p.ProcessId)) { $ids.Add([int]$p.ProcessId) } }
    }
    $ids
}

function Get-Sample([int[]]$ids) {
    $procs = $ids | ForEach-Object { Get-Process -Id $_ -ErrorAction SilentlyContinue }
    $perf = Get-CimInstance Win32_PerfRawData_PerfProc_Process -Property IDProcess, WorkingSetPrivate |
        Where-Object { $ids -contains [int]$_.IDProcess }
    [pscustomobject]@{
        Ws      = ($procs | Measure-Object WorkingSet64 -Sum).Sum
        Private = ($procs | Measure-Object PrivateMemorySize64 -Sum).Sum
        PrivWs  = ($perf | Measure-Object WorkingSetPrivate -Sum).Sum
        Cpu     = ($procs | ForEach-Object { $_.TotalProcessorTime.TotalSeconds } | Measure-Object -Sum).Sum
        Count   = @($procs).Count
    }
}

$ids = Get-Tree $root.Id
$first = Get-Sample $ids
$clock = [Diagnostics.Stopwatch]::StartNew()
$ws = @(); $pws = @(); $pb = @()
while ($clock.Elapsed.TotalSeconds -lt $Seconds) {
    Start-Sleep 1
    $s = Get-Sample $ids
    $ws += $s.Ws; $pws += $s.PrivWs; $pb += $s.Private
}
$last = Get-Sample $ids
if ($last.Count -lt @($ids).Count) { throw 'part of the process tree exited while sampling; measure again' }
$cores = [Environment]::ProcessorCount
$cpu = ($last.Cpu - $first.Cpu) / $clock.Elapsed.TotalSeconds / $cores * 100
$mb = { param($v) '{0:N1}' -f (($v | Measure-Object -Average).Average / 1MB) }
$row = "| $Label | $Scenario | $($last.Count) | $(& $mb $ws) | $(& $mb $pws) | $(& $mb $pb) | $('{0:N2}' -f $cpu) |"
if (-not (Test-Path $Out)) {
    New-Item -ItemType Directory -Force (Split-Path $Out) | Out-Null
    "| Build | Scenario | Processes | Working set MB | Private WS MB (Task Manager) | Private bytes MB | CPU % of machine |`n|---|---|---|---|---|---|---|" | Set-Content $Out -Encoding utf8
}
Add-Content $Out $row -Encoding utf8
$row
if ($Exe) { Stop-Process -Id $ids -ErrorAction SilentlyContinue }
