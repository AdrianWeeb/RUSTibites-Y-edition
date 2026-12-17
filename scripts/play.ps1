# The one normal way to open the game (SPEC-042 D4): optimised build, every core,
# default tick mode. Same command every time, so tps figures are comparable.
#
#   powershell -ExecutionPolicy Bypass -File scripts\play.ps1
#   powershell -ExecutionPolicy Bypass -File scripts\play.ps1 -Save path\to\save.zip
#   powershell -ExecutionPolicy Bypass -File scripts\play.ps1 -Log        # frame log under target\
#   powershell -ExecutionPolicy Bypass -File scripts\play.ps1 -Log -SimThread  # ticks on their own thread (SPEC-046)
#   powershell -ExecutionPolicy Bypass -File scripts\play.ps1 -Perf       # when `release` does not fit the machine
#   powershell -ExecutionPolicy Bypass -File scripts\play.ps1 -FastMath   # breaks bit-exactness
#   powershell -ExecutionPolicy Bypass -File scripts\play.ps1 -DryRun     # print the command, do not run
#
# For debugging use scripts\debug.ps1 (its tps are not valid for measuring).

param(
    [string]$Save,
    [switch]$FastMath,
    [switch]$Log,
    [switch]$SimThread,
    [switch]$Perf,
    [switch]$DryRun
)

$ErrorActionPreference = "Stop"
. (Join-Path $PSScriptRoot "launch_common.ps1")
$root = Split-Path -Parent $PSScriptRoot
$profileName = if ($Perf) { "perf" } else { "release" }
$code = Invoke-RustibitesViewer -Profile $profileName -Save $Save -FastMath:$FastMath -Log:$Log -SimThread:$SimThread -DryRun:$DryRun -Root $root
exit $code
