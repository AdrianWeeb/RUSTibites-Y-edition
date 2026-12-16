# Shared by play.ps1 and debug.ps1 (SPEC-042 D4). Not meant to be run on its own.

function Invoke-RustibitesViewer {
    param(
        [Parameter(Mandatory)][ValidateSet("release", "perf", "dev")][string]$Profile,
        [string]$Save,
        [switch]$FastMath,
        [switch]$Log,
        [switch]$DryRun,
        [string]$Root
    )

    $ErrorActionPreference = "Stop"
    # Toolchain stable-x86_64-pc-windows-gnu needs the MSYS2 UCRT64 tools on PATH.
    $msys = "C:\msys64\ucrt64\bin"
    if (($env:PATH -split ";") -notcontains $msys) { $env:PATH = "$msys;$env:PATH" }

    $cargoArgs = @("run")
    switch ($Profile) {
        "release" { $cargoArgs += "--release" }
        "perf"    { $cargoArgs += @("--profile", "perf") }
    }
    $cargoArgs += @("-p", "bibites-view", "--")
    $viewerArgs = @("--threads", "0")
    if ($FastMath) { $viewerArgs += "--fast-math" }
    if ($Save) { $viewerArgs += $Save }
    $cargoArgs += $viewerArgs

    $logFile = $null
    if ($Log) {
        $env:RUSTIBITES_LOG_FRAMES = "1"
        $stamp = Get-Date -Format "yyyyMMdd-HHmmss"
        $logFile = Join-Path $Root "target\frames-$Profile-$stamp.log"
    } else {
        Remove-Item Env:\RUSTIBITES_LOG_FRAMES -ErrorAction SilentlyContinue
    }

    $flags = @("profile=$Profile", "threads=0 (all cores)", "ticks=default (no --sim-thread)")
    if ($FastMath) { $flags += "fast-math=ON" }
    if ($Log) { $flags += "frame-log=$logFile" }
    if ($Save) { $flags += "save=$Save" }
    Write-Host ("launch: " + ($flags -join "; ")) -ForegroundColor Cyan

    if ($FastMath) {
        Write-Host "WARNING: --fast-math breaks bit-exact determinism (approximations with drift). Declare it in any measurement (SPEC-042 D2)." -ForegroundColor Yellow
    }
    if ($Profile -eq "perf") {
        Write-Host "NOTE: --profile perf (no LTO, ~10 % slower than release). Say so when quoting tps." -ForegroundColor Yellow
    }

    $quoted = $cargoArgs | ForEach-Object { if ($_ -match "\s") { '"' + $_ + '"' } else { $_ } }
    $cmdline = "cargo " + ($quoted -join " ")
    if ($Log) { $cmdline += " 2>> `"$logFile`"" }

    if ($DryRun) {
        Write-Host "dry-run: $cmdline"
        Write-Host ("dry-run: RUSTIBITES_LOG_FRAMES=" + $(if ($Log) { "1" } else { "<unset>" }))
        return 0
    }

    Set-Location $Root
    if ($Log) {
        New-Item -ItemType Directory -Force (Join-Path $Root "target") | Out-Null
        Write-Host "frame log -> $logFile"
        cmd /c $cmdline | Out-Host
    } else {
        & cargo @cargoArgs | Out-Host
    }
    return $LASTEXITCODE
}
