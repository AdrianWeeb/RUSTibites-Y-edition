# SPEC-046 D4: N viewer launches with the same world and engine, one frame log each, and a per-run summary of the cost per tick.
# A run whose us/tick exceeds 1.4x the median of the other runs is marked HIGH LEVEL.
#
#   powershell -ExecutionPolicy Bypass -File scripts\tick_cost_runs.ps1 -Runs 4 -Seconds 60                 # default tick mode
#   powershell -ExecutionPolicy Bypass -File scripts\tick_cost_runs.ps1 -Runs 4 -Seconds 60 -SimThread      # --sim-thread
#   powershell -ExecutionPolicy Bypass -File scripts\tick_cost_runs.ps1 -Runs 4 -Save path\to\save.zip      # same world every run
#   powershell -ExecutionPolicy Bypass -File scripts\tick_cost_runs.ps1 -Analyze a.log,b.log,c.log         # summary of existing logs, no launch
#   powershell -ExecutionPolicy Bypass -File scripts\tick_cost_runs.ps1 -Runs 4 -DryRun                    # print the commands, do not launch
#
# Logs go to target\tick-cost\<timestamp>\run-NN.log, the summary to summary.txt next to them.

[CmdletBinding(PositionalBinding = $false)]
param(
    [int]$Runs = 4,
    [int]$Seconds = 60,
    [string]$Save,
    [switch]$SimThread,
    [double]$Speed = 0,
    [switch]$NoPublish,
    [switch]$FollowFirst,
    [int]$PinCpu = -1,
    [switch]$Perf,
    [switch]$FastMath,
    [string[]]$Analyze,
    [switch]$DryRun
)

$ErrorActionPreference = "Stop"
. (Join-Path $PSScriptRoot "launch_common.ps1")
. (Join-Path $PSScriptRoot "tick_cost_analysis.ps1")
$root = Split-Path -Parent $PSScriptRoot

if ($Analyze) {
    # `-File` passes `a.log,b.log` as one string: split it.
    $Analyze = @($Analyze | ForEach-Object { $_ -split ',' } | Where-Object { $_ })
    Format-TickCostSummary -Runs (Get-TickCostSummary -Paths $Analyze) | Out-Host
    exit 0
}

if (-not (Test-TickCostRunCount -Runs $Runs)) {
    Write-Host "error: -Runs must be between 1 and 16 (got $Runs)." -ForegroundColor Red
    exit 2
}
if ($Seconds -lt 5) {
    Write-Host "error: -Seconds must be at least 5 (got $Seconds)." -ForegroundColor Red
    exit 2
}

$profileName = if ($Perf) { "perf" } else { "release" }
$stamp = Get-Date -Format "yyyyMMdd-HHmmss"
$outDir = Join-Path $root "target\tick-cost\$stamp"
$mode = if ($SimThread) { "--sim-thread" } else { "default tick mode" }
if ($Speed -gt 0) { $mode += ", x$Speed" }
if ($NoPublish) { $mode += ", no snapshots" }
if ($PinCpu -ge 0) { $mode += ", pinned to cpu $PinCpu" }
Write-Host "tick-cost: $Runs run(s) x $Seconds s, $mode, logs in $outDir" -ForegroundColor Cyan

$logs = @()
for ($i = 1; $i -le $Runs; $i++) {
    $logFile = Join-Path $outDir ("run-{0:D2}.log" -f $i)
    $logs += $logFile
    Write-Host ("--- run {0}/{1} ---" -f $i, $Runs) -ForegroundColor Cyan
    $code = Invoke-RustibitesViewer -Profile $profileName -Save $Save -FastMath:$FastMath -Log -SimThread:$SimThread -Speed $Speed -FollowFirst:$FollowFirst -NoPublish:$NoPublish -PinCpu $PinCpu `
        -DryRun:$DryRun -Root $root -Seconds $Seconds -LogPath $logFile
    if ($code -ne 0) { Write-Host "error: run $i failed (exit $code); stopping." -ForegroundColor Red; exit $code }
}

if ($DryRun) { exit 0 }

$summary = @(Format-TickCostSummary -Runs (Get-TickCostSummary -Paths $logs))
$summary | Out-Host
$summary | Set-Content -LiteralPath (Join-Path $outDir "summary.txt") -Encoding utf8
exit 0
