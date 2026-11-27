<#
.SYNOPSIS
    Leak test for Windows: runs many break cycles and records the app's own
    memory, handles, threads, and window objects after each one.

.DESCRIPTION
    The break windows are created, loaded, and closed as usual, but never
    shown (MINU_TEST_HIDDEN=1), so this can run while you work. A real leak
    shows up as steady growth from cycle to cycle.

.EXAMPLE
    ./scripts/leak-test.ps1 -Cycles 30
#>
param(
    [string]$Exe = (Join-Path $PSScriptRoot '..\target\release\minu-prototype.exe'),
    [int]$Cycles = 30,
    [int]$WarmUp = 5
)

Set-StrictMode -Version 3
$ErrorActionPreference = 'Stop'

Add-Type -TypeDefinition @'
using System;
using System.Runtime.InteropServices;
public static class Gui {
    [DllImport("user32.dll")] public static extern uint GetGuiResources(IntPtr process, uint flags);
}
'@

$Exe = (Resolve-Path $Exe).Path
$Log = Join-Path ([IO.Path]::GetTempPath()) 'minu-prototype-leak.log'
if (Test-Path $Log) { Remove-Item $Log }
$settings = @{
    MINU_LOG = $Log; MINU_WORK_SECS = '6'; MINU_BREAK_SECS = '2'; MINU_IDLE_PAUSE_SECS = '1000000'
    MINU_IDLE_RESET_SECS = '1000000'; MINU_IGNORE_QUIET = '1'; MINU_TEST_HIDDEN = '1'
    MINU_NOTICE_SECS = '0'; MINU_EXIT_AFTER_SECS = "$($Cycles * 12 + 30)"
}
foreach ($name in $settings.Keys) { Set-Item "env:$name" $settings[$name] }
$process = Start-Process -FilePath $Exe -PassThru
foreach ($name in $settings.Keys) { Remove-Item "env:$name" }

function Get-Count([string]$Pattern) {
    if (-not (Test-Path $Log)) { return 0 }
    return @(Get-Content -Path $Log -Encoding UTF8 | Where-Object { $_ -match $Pattern }).Count
}

$samples = @()
for ($cycle = 1; $cycle -le $Cycles; $cycle++) {
    $deadline = (Get-Date).AddSeconds(60)
    while ((Get-Count 'break-end') -lt $cycle) {
        if ((Get-Date) -gt $deadline) { throw "break $cycle did not end in time; see $Log" }
        Start-Sleep -Milliseconds 200
    }
    Start-Sleep -Seconds 3  # let WebView2 shut down before sampling
    $p = Get-Process -Id $process.Id
    $samples += [pscustomobject]@{
        Cycle       = $cycle
        PrivateMB   = [math]::Round($p.PrivateMemorySize64 / 1MB, 2)
        WorkingSetMB = [math]::Round($p.WorkingSet64 / 1MB, 2)
        Handles     = $p.HandleCount
        Threads     = $p.Threads.Count
        UserObjects = [Gui]::GetGuiResources($p.Handle, 1)
        GdiObjects  = [Gui]::GetGuiResources($p.Handle, 0)
        Children    = @(Get-CimInstance Win32_Process -Filter "ParentProcessId=$($process.Id)").Count
    }
    Write-Host ("cycle {0,3}: private {1,6} MB, handles {2,4}, threads {3,3}, USER {4,3}, GDI {5,3}" -f
        $cycle, $samples[-1].PrivateMB, $samples[-1].Handles, $samples[-1].Threads, $samples[-1].UserObjects, $samples[-1].GdiObjects)
}
[void]$process.WaitForExit(60000)

# Growth per cycle after the warm-up (least squares slope).
function Get-Slope([object[]]$Rows, [string]$Property) {
    $xs = $Rows | ForEach-Object { [double]$_.Cycle }
    $ys = $Rows | ForEach-Object { [double]$_.$Property }
    $n = $xs.Count
    $mx = ($xs | Measure-Object -Average).Average
    $my = ($ys | Measure-Object -Average).Average
    $num = 0.0; $den = 0.0
    for ($i = 0; $i -lt $n; $i++) { $num += ($xs[$i] - $mx) * ($ys[$i] - $my); $den += ($xs[$i] - $mx) * ($xs[$i] - $mx) }
    if ($den -eq 0) { return 0 }
    return $num / $den
}
$steady = @($samples | Where-Object { $_.Cycle -gt $WarmUp })
Write-Host ''
Write-Host ("Private memory: {0} MB after cycle 1, {1} MB after cycle {2}; growth after warm-up: {3:N1} KB per break" -f
    $samples[0].PrivateMB, $samples[-1].PrivateMB, $Cycles, ((Get-Slope $steady 'PrivateMB') * 1024))
Write-Host ("Handles: {0} -> {1}; threads: {2} -> {3}; USER objects: {4} -> {5}; GDI objects: {6} -> {7}" -f
    $samples[0].Handles, $samples[-1].Handles, $samples[0].Threads, $samples[-1].Threads,
    $samples[0].UserObjects, $samples[-1].UserObjects, $samples[0].GdiObjects, $samples[-1].GdiObjects)
