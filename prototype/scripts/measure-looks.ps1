<#
.SYNOPSIS
    Measures what each break screen look costs on Windows: CPU, graphics (GPU),
    and memory during a break, and that the app falls back to near 0% CPU and
    a few MB of memory in the tray afterwards.

.DESCRIPTION
    Heads-up: this opens one test break per look, on every monitor (25 seconds
    each, 8 looks by default, about 9 minutes in all). Please don't press Esc
    or use the computer meanwhile: other work on the screen changes the
    graphics numbers.

    For each look it starts the app, waits in the tray, shows one break, and
    measures:
    - CPU: the app and its WebView2 processes, and the Desktop Window Manager
      (dwm.exe), which puts every window on the screen.
    - GPU: the 3D engine's use by the app, by dwm.exe, and by all processes,
      as Task Manager counts it; and the app's graphics memory.
    - Memory: private working set of the app and its WebView2 processes
      (Task Manager's "Memory" column).

.EXAMPLE
    ./scripts/measure-looks.ps1
    ./scripts/measure-looks.ps1 -Looks plain, animated -OutFile looks.json
#>
param(
    [string]$Exe = (Join-Path $PSScriptRoot '..\target\release\minu-prototype.exe'),
    [string[]]$Looks = @('plain', 'see-through', 'animated', 'animated-main', 'see-through-animated',
        'see-through-animated-main', 'window', 'blur'),
    [int]$BreakSeconds = 25,
    [int]$SampleSeconds = 10,
    [string]$OutFile
)

Set-StrictMode -Version 3
$ErrorActionPreference = 'Stop'

# Each look is a set of environment variables (see the README).
$LookVariables = [ordered]@{
    'plain'                = @{}
    'see-through'          = @{ MINU_BREAK_OPACITY = '0.6'; MINU_BREAK_FADE = 'fade' }
    'animated'             = @{ MINU_BREAK_SCENE = 'bubbles' }
    'animated-main'        = @{ MINU_BREAK_SCENE = 'bubbles'; MINU_BREAK_SCENE_MONITORS = 'main' }
    'see-through-animated' = @{ MINU_BREAK_OPACITY = '0.6'; MINU_BREAK_FADE = 'fade'; MINU_BREAK_SCENE = 'bubbles' }
    'see-through-animated-main' = @{ MINU_BREAK_OPACITY = '0.6'; MINU_BREAK_FADE = 'fade'; MINU_BREAK_SCENE = 'bubbles'
        MINU_BREAK_SCENE_MONITORS = 'main' }
    'window'               = @{ MINU_BREAK_STYLE = 'window'; MINU_BREAK_OPACITY = '0.9'; MINU_BREAK_FADE = 'zoom'; MINU_BREAK_SCENE = 'bubbles' }
    'blur'                 = @{ MINU_BREAK_OPACITY = '0.35'; MINU_BREAK_FADE = 'fade'; MINU_BREAK_BLUR = '1' }
}
$WorkSeconds = 20   # the break comes 20 s after start; the tray is measured before it
$NoticeSeconds = 3

$Exe = (Resolve-Path $Exe).Path
$Log = Join-Path ([IO.Path]::GetTempPath()) 'minu-prototype-looks.log'
$Cores = [Environment]::ProcessorCount
$AllVariables = @('MINU_LOG', 'MINU_WORK_SECS', 'MINU_BREAK_SECS', 'MINU_NOTICE_SECS', 'MINU_IDLE_PAUSE_SECS',
    'MINU_IDLE_RESET_SECS', 'MINU_IGNORE_QUIET', 'MINU_EXIT_AFTER_SECS', 'MINU_BREAK_STYLE', 'MINU_BREAK_OPACITY',
    'MINU_BREAK_FADE', 'MINU_BREAK_SCENE', 'MINU_BREAK_SCENE_MONITORS', 'MINU_BREAK_BLUR', 'MINU_TEST_HIDDEN')

function Start-Prototype([hashtable]$Look, [int]$ExitAfter = ($WorkSeconds + $BreakSeconds + $SampleSeconds + 8)) {
    if (Test-Path $Log) { Remove-Item $Log }
    $vars = @{
        MINU_LOG = $Log; MINU_WORK_SECS = "$WorkSeconds"; MINU_BREAK_SECS = "$BreakSeconds"
        MINU_NOTICE_SECS = "$NoticeSeconds"; MINU_IGNORE_QUIET = '1'   # break even during a call
        MINU_IDLE_PAUSE_SECS = '1000000'; MINU_IDLE_RESET_SECS = '1000000'   # your idle time must not stop the timer
        MINU_EXIT_AFTER_SECS = "$ExitAfter"
    }
    foreach ($key in $Look.Keys) { $vars[$key] = $Look[$key] }
    foreach ($key in $vars.Keys) { Set-Item "env:$key" $vars[$key] }
    try { return Start-Process -FilePath $Exe -PassThru }
    finally { foreach ($name in $AllVariables) { Remove-Item "env:$name" -ErrorAction SilentlyContinue } }
}

function Wait-LogLine([string]$Pattern, [int]$TimeoutSec = 90) {
    $deadline = (Get-Date).AddSeconds($TimeoutSec)
    while ((Get-Date) -lt $deadline) {
        if (Test-Path $Log) {
            $line = Get-Content -Path $Log -Encoding UTF8 | Where-Object { $_ -match $Pattern } | Select-Object -First 1
            if ($line) { return $line }
        }
        Start-Sleep -Milliseconds 100
    }
    throw "Timed out waiting for '$Pattern' in $Log"
}

# Sum, maximum, and average that also work on an empty list (in strict mode).
function Get-Sum($Items, [string]$Property) {
    $total = 0.0
    foreach ($item in @($Items)) { $total += [double]$item.$Property }
    return $total
}

function Get-Max($Values) {
    $max = 0.0
    foreach ($value in @($Values)) { if ([double]$value -gt $max) { $max = [double]$value } }
    return $max
}

function Get-Average($Values) {
    $list = @($Values)
    if ($list.Count -eq 0) { return 0.0 }
    $total = 0.0
    foreach ($value in $list) { $total += [double]$value }
    return [math]::Round($total / $list.Count, 1)
}

function Get-TreeIds([int]$RootId, $All) {
    $ids = New-Object System.Collections.Generic.List[int]
    $ids.Add($RootId)
    for ($i = 0; $i -lt $ids.Count; $i++) {
        foreach ($p in $All) {
            if ($p.ParentProcessId -eq $ids[$i] -and $p.ProcessId -ne $ids[$i]) { $ids.Add([int]$p.ProcessId) }
        }
    }
    return , $ids.ToArray()
}

# CPU time (ms) of each process in the app's tree and of dwm.exe.
# Win32_Process can read dwm.exe's times without administrator rights.
function Get-CpuSnapshot([int]$RootId) {
    $all = @(Get-CimInstance Win32_Process -Property ProcessId, ParentProcessId, Name, KernelModeTime, UserModeTime)
    $tree = Get-TreeIds $RootId $all
    $app = @{}; $dwm = @{}
    foreach ($p in $all) {
        $ms = ([double]$p.KernelModeTime + [double]$p.UserModeTime) / 10000
        if ($tree -contains [int]$p.ProcessId) { $app[[int]$p.ProcessId] = $ms }
        elseif ($p.Name -eq 'dwm.exe') { $dwm[[int]$p.ProcessId] = $ms }
    }
    [pscustomobject]@{ At = Get-Date; App = $app; Dwm = $dwm; Tree = $tree; DwmIds = @($dwm.Keys) }
}

# CPU used between two snapshots, by the processes that ran through both
# (WebView2 processes may still be exiting after a break).
function Get-CpuUse($Start, $End) {
    $wallMs = ($End.At - $Start.At).TotalMilliseconds
    $used = {
        param($before, $after)
        $total = 0.0
        foreach ($id in $after.Keys) { if ($before.ContainsKey($id)) { $total += $after[$id] - $before[$id] } }
        $total
    }
    $app = & $used $Start.App $End.App
    $dwm = & $used $Start.Dwm $End.Dwm
    [pscustomobject]@{
        AppPercentOfOneCore = [math]::Round(100 * $app / $wallMs, 2)
        AppPercentOfAll     = [math]::Round(100 * $app / ($wallMs * $Cores), 2)
        DwmPercentOfOneCore = [math]::Round(100 * $dwm / $wallMs, 2)
    }
}

# The 3D engine's use, as Task Manager counts it: per engine, the sum over
# processes; the busiest engine counts. Averaged over one sample per second.
function Get-GpuUse([int[]]$AppIds, [int[]]$DwmIds, [int]$Seconds) {
    $app = @(); $dwm = @(); $all = @()
    for ($s = 0; $s -lt $Seconds; $s++) {
        $started = Get-Date
        $engines = @{}
        foreach ($e in @(Get-CimInstance Win32_PerfFormattedData_GPUPerformanceCounters_GPUEngine -Property Name, UtilizationPercentage)) {
            if ($e.Name -notmatch '^pid_(\d+)_(.+_engtype_3D)$') { continue }
            $id = [int]$Matches[1]; $engine = $Matches[2]
            if (-not $engines.ContainsKey($engine)) { $engines[$engine] = @{ App = 0.0; Dwm = 0.0; All = 0.0 } }
            $value = [double]$e.UtilizationPercentage
            $engines[$engine].All += $value
            if ($AppIds -contains $id) { $engines[$engine].App += $value }
            if ($DwmIds -contains $id) { $engines[$engine].Dwm += $value }
        }
        $app += Get-Max ($engines.Values | ForEach-Object { $_.App })
        $dwm += Get-Max ($engines.Values | ForEach-Object { $_.Dwm })
        $all += Get-Max ($engines.Values | ForEach-Object { $_.All })
        $rest = 1000 - ((Get-Date) - $started).TotalMilliseconds
        if ($rest -gt 0) { Start-Sleep -Milliseconds ([int]$rest) }
    }
    [pscustomobject]@{ AppPercent = Get-Average $app; DwmPercent = Get-Average $dwm; AllPercent = Get-Average $all }
}

function Get-TreeMemory([int[]]$Ids) {
    $perf = @(Get-CimInstance Win32_PerfFormattedData_PerfProc_Process -Property IDProcess, WorkingSetPrivate |
        Where-Object { $Ids -contains [int]$_.IDProcess })
    $gpu = @(Get-CimInstance Win32_PerfFormattedData_GPUPerformanceCounters_GPUProcessMemory -Property Name, DedicatedUsage, SharedUsage |
        Where-Object { $_.Name -match '^pid_(\d+)_' -and $Ids -contains [int]$Matches[1] })
    [pscustomobject]@{
        Processes = $perf.Count
        MemoryMB  = [math]::Round((Get-Sum $perf 'WorkingSetPrivate') / 1MB, 1)
        GpuMemMB  = [math]::Round(((Get-Sum $gpu 'DedicatedUsage') + (Get-Sum $gpu 'SharedUsage')) / 1MB, 1)
    }
}

Write-Host "Measuring the break screen looks of $Exe"
Write-Host "Heads-up: $($Looks.Count) test breaks of $BreakSeconds s will cover your screens. Please don't use the computer meanwhile."

# Warm up: the first WebView2 start after a build is slow, which would delay
# the first break. These windows load hidden and never show.
$warmUp = Start-Prototype @{ MINU_WORK_SECS = '2'; MINU_NOTICE_SECS = '0'; MINU_BREAK_SECS = '2'; MINU_TEST_HIDDEN = '1' } -ExitAfter 10
[void]$warmUp.WaitForExit(30000)

$results = @()
foreach ($name in $Looks) {
    if (-not $LookVariables.Contains($name)) { throw "Unknown look '$name'. Known: $($LookVariables.Keys -join ', ')" }
    Write-Host "== $name =="
    $process = Start-Prototype $LookVariables[$name]
    [void](Wait-LogLine 'tray-ready')

    # In the tray, before the break.
    Start-Sleep -Seconds 4
    $a = Get-CpuSnapshot $process.Id
    $trayGpu = Get-GpuUse $a.Tree $a.DwmIds $SampleSeconds
    $b = Get-CpuSnapshot $process.Id
    $trayCpu = Get-CpuUse $a $b
    $trayMemory = Get-TreeMemory $b.Tree

    # During the break, after it has faded in.
    [void](Wait-LogLine 'break-shown')
    Start-Sleep -Seconds 2
    $a = Get-CpuSnapshot $process.Id
    $breakGpu = Get-GpuUse $a.Tree $a.DwmIds $SampleSeconds
    $b = Get-CpuSnapshot $process.Id
    $breakCpu = Get-CpuUse $a $b
    $breakMemory = Get-TreeMemory $b.Tree

    # Back in the tray: the break windows (and WebView2) are gone.
    [void](Wait-LogLine 'break-end' ($BreakSeconds + 30))
    Start-Sleep -Seconds 3
    $a = Get-CpuSnapshot $process.Id
    Start-Sleep -Seconds $SampleSeconds
    $b = Get-CpuSnapshot $process.Id
    $afterCpu = Get-CpuUse $a $b
    $afterMemory = Get-TreeMemory $b.Tree
    if ($process.HasExited) { Write-Warning "$name`: the app quit before the measurement after the break ended" }

    if (-not $process.WaitForExit(30000)) { Stop-Process -Id $process.Id -Force }
    $pages = @(Get-Content -Path $Log -Encoding UTF8 | Where-Object { $_ -match ' page ' } |
        ForEach-Object { $_ -replace '^\d+ \+\d+ms ', '' })
    $results += [pscustomobject]@{
        Look               = $name
        Settings           = ($LookVariables[$name].GetEnumerator() | Sort-Object Name | ForEach-Object { "$($_.Name)=$($_.Value)" }) -join ' '
        TrayCpuPercent     = $trayCpu.AppPercentOfOneCore
        TrayMemoryMB       = $trayMemory.MemoryMB
        TrayDwmCpuPercent  = $trayCpu.DwmPercentOfOneCore
        TrayGpuAll         = $trayGpu.AllPercent
        BreakCpuPercent    = $breakCpu.AppPercentOfOneCore
        BreakCpuPercentAll = $breakCpu.AppPercentOfAll
        BreakDwmCpuPercent = $breakCpu.DwmPercentOfOneCore
        BreakGpuApp        = $breakGpu.AppPercent
        BreakGpuDwm        = $breakGpu.DwmPercent
        BreakGpuAll        = $breakGpu.AllPercent
        BreakMemoryMB      = $breakMemory.MemoryMB
        BreakGpuMemoryMB   = $breakMemory.GpuMemMB
        BreakProcesses     = $breakMemory.Processes
        AfterCpuPercent    = $afterCpu.AppPercentOfOneCore
        AfterMemoryMB      = $afterMemory.MemoryMB
        AfterProcesses     = $afterMemory.Processes
        Pages              = $pages
    }
    Start-Sleep -Seconds 3
}

$os = Get-CimInstance Win32_OperatingSystem
$gpuName = (Get-CimInstance Win32_VideoController | Select-Object -First 1).Name
Write-Host ''
Write-Host "System: $($os.Caption) $($os.Version), $Cores logical cores, $gpuName"
Write-Host 'CPU in % of one core; GPU in % of the 3D engine (as Task Manager counts it); memory in MB (private working set).'
$results | Format-Table Look, TrayCpuPercent, TrayMemoryMB, BreakCpuPercent, BreakDwmCpuPercent, TrayDwmCpuPercent -AutoSize | Out-String | Write-Host
$results | Format-Table Look, BreakGpuApp, BreakGpuDwm, BreakGpuAll, TrayGpuAll, BreakMemoryMB, BreakGpuMemoryMB, BreakProcesses -AutoSize | Out-String | Write-Host
$results | Format-Table Look, AfterCpuPercent, AfterMemoryMB, AfterProcesses -AutoSize | Out-String | Write-Host

if ($OutFile) {
    [pscustomobject]@{
        Date    = (Get-Date).ToString('yyyy-MM-dd')
        System  = "$($os.Caption) $($os.Version), $Cores logical cores, $gpuName"
        Results = $results
    } | ConvertTo-Json -Depth 5 | Set-Content -Path $OutFile -Encoding UTF8
    Write-Host "Saved $OutFile"
}
