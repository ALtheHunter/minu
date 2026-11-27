<#
.SYNOPSIS
    Measures the Minu prototype on Windows: startup time, memory and CPU while
    it waits in the tray, memory during and after breaks, break window timing,
    and file sizes.

.DESCRIPTION
    Heads-up: this opens short test breaks on every monitor (8 seconds each,
    3 times by default). Press Esc to skip one; the numbers are still valid.

    Memory is summed over the whole process tree: the app plus the WebView2
    processes it starts. "Private working set" is what Task Manager shows as
    "Memory".

.EXAMPLE
    ./scripts/measure.ps1
    ./scripts/measure.ps1 -Exe ./target/release/minu-prototype.exe -OutFile results.json
#>
param(
    [string]$Exe = (Join-Path $PSScriptRoot '..\target\release\minu-prototype.exe'),
    [int]$StartupRuns = 5,
    [int]$IdleSeconds = 60,
    [int]$Breaks = 3,
    [int]$WorkSeconds = 20,
    [int]$BreakSeconds = 8,
    [string]$OutFile
)

Set-StrictMode -Version 3
$ErrorActionPreference = 'Stop'

$Exe = (Resolve-Path $Exe).Path
$Log = Join-Path ([IO.Path]::GetTempPath()) 'minu-prototype-measure.log'
$Cores = [Environment]::ProcessorCount
$TestVariables = 'MINU_LOG', 'MINU_WORK_SECS', 'MINU_BREAK_SECS', 'MINU_IDLE_PAUSE_SECS',
    'MINU_IDLE_RESET_SECS', 'MINU_IGNORE_QUIET', 'MINU_NOTICE_SECS', 'MINU_EXIT_AFTER_SECS'

function Get-EpochMs { [DateTimeOffset]::UtcNow.ToUnixTimeMilliseconds() }

function Start-Prototype([int]$WorkSecs, [int]$ExitAfterSecs) {
    if (Test-Path $Log) { Remove-Item $Log }
    $env:MINU_LOG = $Log
    $env:MINU_WORK_SECS = "$WorkSecs"
    $env:MINU_BREAK_SECS = "$BreakSeconds"
    $env:MINU_IDLE_PAUSE_SECS = '1000000'  # your idle time must not stop the timer
    $env:MINU_IDLE_RESET_SECS = '1000000'
    $env:MINU_IGNORE_QUIET = '1'           # break even if you are in a call
    $env:MINU_NOTICE_SECS = '0'            # time the break windows from a cold start
    $env:MINU_EXIT_AFTER_SECS = "$ExitAfterSecs"
    $startedMs = Get-EpochMs
    $process = Start-Process -FilePath $Exe -PassThru
    foreach ($name in $TestVariables) { Remove-Item "env:$name" -ErrorAction SilentlyContinue }
    [pscustomobject]@{ Process = $process; StartedMs = $startedMs }
}

function Stop-Prototype($Run) {
    # The app quits by itself (MINU_EXIT_AFTER_SECS), which also removes its
    # tray icon. Kill it only if it is still running after that.
    if (-not $Run.Process.WaitForExit(15000)) {
        Get-TreeIds $Run.Process.Id | ForEach-Object { Stop-Process -Id $_ -Force -ErrorAction SilentlyContinue }
    }
}

function Wait-LogLine([string]$Pattern, [int]$Index = 0, [int]$TimeoutSec = 120) {
    $deadline = (Get-Date).AddSeconds($TimeoutSec)
    while ((Get-Date) -lt $deadline) {
        if (Test-Path $Log) {
            $lines = @(Get-Content -Path $Log -Encoding UTF8 | Where-Object { $_ -match $Pattern })
            if ($lines.Count -gt $Index) { return $lines[$Index] }
        }
        Start-Sleep -Milliseconds 100
    }
    throw "Timed out waiting for '$Pattern' (#$($Index + 1)) in $Log"
}

function Get-LineEpoch([string]$Line) { [int64]($Line.Split(' ')[0]) }

function Get-Field([string]$Line, [string]$Name) {
    if ($Line -match "\b$Name=(\d+)") { return [int]$Matches[1] }
    return $null
}

function Get-TreeIds([int]$RootId) {
    $all = @(Get-CimInstance Win32_Process -Property ProcessId, ParentProcessId)
    $ids = New-Object System.Collections.Generic.List[int]
    $ids.Add($RootId)
    for ($i = 0; $i -lt $ids.Count; $i++) {
        foreach ($p in $all) {
            if ($p.ParentProcessId -eq $ids[$i] -and $p.ProcessId -ne $ids[$i]) { $ids.Add([int]$p.ProcessId) }
        }
    }
    return , $ids.ToArray()
}

function Get-TreeMemory([int]$RootId, [string]$Label) {
    $ids = Get-TreeIds $RootId
    $perf = @(Get-CimInstance Win32_PerfFormattedData_PerfProc_Process | Where-Object { $ids -contains [int]$_.IDProcess })
    $procs = @(Get-Process -Id $ids -ErrorAction SilentlyContinue)
    $sum = { param($items, $property) $s = ($items | Measure-Object -Property $property -Sum).Sum; if ($s) { $s } else { 0 } }
    [pscustomobject]@{
        When                = $Label
        Processes           = $procs.Count
        PrivateWorkingSetMB = [math]::Round((& $sum $perf 'WorkingSetPrivate') / 1MB, 1)
        WorkingSetMB        = [math]::Round((& $sum $procs 'WorkingSet64') / 1MB, 1)
        PrivateBytesMB      = [math]::Round((& $sum $procs 'PrivateMemorySize64') / 1MB, 1)
        Detail              = ($perf | Sort-Object WorkingSetPrivate -Descending | ForEach-Object {
                '{0} {1:N1}' -f ($_.Name -replace '#\d+$', ''), ($_.WorkingSetPrivate / 1MB) }) -join ', '
    }
}

function Get-TreeCpuMs([int]$RootId) {
    $total = 0.0
    foreach ($p in @(Get-Process -Id (Get-TreeIds $RootId) -ErrorAction SilentlyContinue)) {
        $total += $p.TotalProcessorTime.TotalMilliseconds
    }
    return $total
}

function Get-Median([double[]]$Values) {
    $sorted = @($Values | Sort-Object)
    $mid = [math]::Floor($sorted.Count / 2)
    if ($sorted.Count % 2) { return $sorted[$mid] }
    return ($sorted[$mid - 1] + $sorted[$mid]) / 2
}

Write-Host "Measuring $Exe"
Write-Host "Heads-up: $Breaks test breaks of $BreakSeconds s will cover your screens. Press Esc to skip one."

# 1. Startup: process start until the tray icon exists.
$startup = @()
for ($i = 1; $i -le $StartupRuns; $i++) {
    $run = Start-Prototype -WorkSecs 100000 -ExitAfterSecs 3
    $line = Wait-LogLine 'tray-ready'
    $startup += [pscustomobject]@{
        Run         = $i
        TotalMs     = (Get-LineEpoch $line) - $run.StartedMs
        InProcessMs = Get-Field $line 'startup_ms'
    }
    Stop-Prototype $run
    Start-Sleep -Seconds 2
}
Write-Host "Startup runs: $(($startup | ForEach-Object { $_.TotalMs }) -join ', ') ms"

# 2. Waiting in the tray: memory and CPU.
$memory = @()
$run = Start-Prototype -WorkSecs 100000 -ExitAfterSecs ($IdleSeconds + 25)
[void](Wait-LogLine 'tray-ready')
$idleBackend = (Wait-LogLine 'idle backend=') -replace '^.*idle backend=', ''
Start-Sleep -Seconds 10
$memory += Get-TreeMemory $run.Process.Id 'In the tray, 10 s after start'
$cpuStart = Get-TreeCpuMs $run.Process.Id
$wallStart = Get-Date
Start-Sleep -Seconds $IdleSeconds
$cpuMs = (Get-TreeCpuMs $run.Process.Id) - $cpuStart
$wallMs = ((Get-Date) - $wallStart).TotalMilliseconds
$memory += Get-TreeMemory $run.Process.Id "In the tray, after $IdleSeconds s more"
Stop-Prototype $run
$idleCpu = [pscustomobject]@{
    Seconds            = $IdleSeconds
    CpuMs              = [math]::Round($cpuMs, 1)
    PercentOfOneCore   = [math]::Round(100 * $cpuMs / $wallMs, 3)
    PercentOfAllCores  = [math]::Round(100 * $cpuMs / ($wallMs * $Cores), 4)
}
Write-Host "Idle CPU: $($idleCpu.CpuMs) ms over $IdleSeconds s"

# 3. Breaks: memory while break windows are open and after they close.
$timing = @()
$run = Start-Prototype -WorkSecs $WorkSeconds -ExitAfterSecs ($Breaks * ($WorkSeconds + $BreakSeconds + 3) + 30)
[void](Wait-LogLine 'tray-ready')
for ($b = 0; $b -lt $Breaks; $b++) {
    $start = Wait-LogLine 'break-start' $b
    $shown = Wait-LogLine 'break-shown' $b 30
    Start-Sleep -Seconds 2
    $memory += Get-TreeMemory $run.Process.Id "During break $($b + 1)"
    [void](Wait-LogLine 'break-end' $b 60)
    Start-Sleep -Seconds 8
    $memory += Get-TreeMemory $run.Process.Id "8 s after break $($b + 1)"
    $timing += [pscustomobject]@{
        Break      = $b + 1
        Windows    = Get-Field $start 'windows'
        BuildMs    = Get-Field $start 'build_ms'
        AllShownMs = Get-Field $shown 'ms'
    }
}
$windowLines = @(Get-Content -Path $Log -Encoding UTF8 | Where-Object { $_ -match '^\d+ \+\d+ms break-\d+ monitor=' })
Stop-Prototype $run

# 4. Sizes.
$exeItem = Get-Item $Exe
$installer = Get-ChildItem -Path (Join-Path $exeItem.DirectoryName 'bundle\nsis') -Filter '*.exe' -ErrorAction SilentlyContinue |
    Sort-Object LastWriteTime -Descending | Select-Object -First 1

$webView2 = (Get-ItemProperty 'HKLM:\SOFTWARE\WOW6432Node\Microsoft\EdgeUpdate\Clients\{F3017226-FE2A-4295-8BDF-00C3A9A7E4C5}' -ErrorAction SilentlyContinue).pv
$os = Get-CimInstance Win32_OperatingSystem
$result = [pscustomobject]@{
    Date             = (Get-Date).ToString('yyyy-MM-dd')
    System           = "$($os.Caption) $($os.Version), $Cores logical cores, $([math]::Round($os.TotalVisibleMemorySize / 1MB, 1)) GB RAM"
    WebView2         = $webView2
    IdleBackend      = $idleBackend
    ExeMB            = [math]::Round($exeItem.Length / 1MB, 2)
    InstallerMB      = if ($installer) { [math]::Round($installer.Length / 1MB, 2) } else { $null }
    StartupMedianMs  = Get-Median ($startup | ForEach-Object { [double]$_.TotalMs })
    Startup          = $startup
    IdleCpu          = $idleCpu
    Memory           = $memory
    BreakTiming      = $timing
    BreakWindows     = $windowLines | ForEach-Object { $_ -replace '^\d+ \+\d+ms ', '' }
}

Write-Host ''
Write-Host '== Sizes =='
Write-Host "exe: $($result.ExeMB) MB; installer (NSIS): $(if ($result.InstallerMB) { "$($result.InstallerMB) MB" } else { 'not built' })"
Write-Host "== Startup (process start to tray icon), median: $($result.StartupMedianMs) ms =="
$startup | Format-Table -AutoSize | Out-String | Write-Host
Write-Host '== Idle CPU =='
$idleCpu | Format-Table -AutoSize | Out-String | Write-Host
Write-Host '== Memory (whole process tree) =='
$memory | Format-Table When, Processes, PrivateWorkingSetMB, WorkingSetMB, PrivateBytesMB -AutoSize | Out-String | Write-Host
$memory | ForEach-Object { Write-Host "  $($_.When): $($_.Detail)" }
Write-Host ''
Write-Host '== Break windows (ms from break start) =='
$timing | Format-Table -AutoSize | Out-String | Write-Host
$result.BreakWindows | ForEach-Object { Write-Host "  $_" }

if ($OutFile) {
    $result | ConvertTo-Json -Depth 5 | Set-Content -Path $OutFile -Encoding UTF8
    Write-Host "Saved $OutFile"
}
