# Debug launcher (SPEC-042 D4): `dev` build, ONLY for debugging. Its tps are not
# valid for measuring or comparing; use scripts\play.ps1 for that.
#
#   powershell -ExecutionPolicy Bypass -File scripts\debug.ps1 [-Save <path>] [-FastMath] [-Log] [-DryRun]

param(
    [string]$Save,
    [switch]$FastMath,
    [switch]$Log,
    [switch]$DryRun
)

$ErrorActionPreference = "Stop"
. (Join-Path $PSScriptRoot "launch_common.ps1")
$root = Split-Path -Parent $PSScriptRoot
Write-Host "================================================================" -ForegroundColor Red
Write-Host " DEBUG BUILD (dev): tps here do NOT count for measuring.         " -ForegroundColor Red
Write-Host " Use scripts\play.ps1 to play or to compare numbers.             " -ForegroundColor Red
Write-Host "================================================================" -ForegroundColor Red
$code = Invoke-RustibitesViewer -Profile "dev" -Save $Save -FastMath:$FastMath -Log:$Log -DryRun:$DryRun -Root $root
exit $code
