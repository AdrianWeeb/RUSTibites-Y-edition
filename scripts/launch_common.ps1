# Shared by play.ps1 and debug.ps1 (SPEC-042 D4). Not meant to be run on its own.

function Invoke-RustibitesViewer {
    param(
        [Parameter(Mandatory)][ValidateSet("release", "perf", "dev")][string]$Profile,
        [string]$Save,
        [switch]$FastMath,
        [switch]$Log,
        [switch]$SimThread,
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
    # SPEC-046 D1: the ticks run on the simulation thread. Otherwise the default mode, whatever the environment says.
    if ($SimThread) { $viewerArgs += "--sim-thread" }
    else { Remove-Item Env:\RUSTIBITES_SIM_THREAD -ErrorAction SilentlyContinue }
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

    $flags = @("profile=$Profile", "threads=0 (all cores)", $(if ($SimThread) { "ticks=simulation thread (--sim-thread)" } else { "ticks=default (no --sim-thread)" }))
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

    # -Save must exist: the release exe has no console, so a bad path would
    # otherwise die silently (exit 1, stderr invisible).
    if ($Save -and -not (Test-Path -LiteralPath $Save)) {
        Write-Host "error: -Save path does not exist: $Save" -ForegroundColor Red
        Write-Host "       Check the path, or run without -Save to open the main menu." -ForegroundColor Red
        return 2
    }

    Set-Location $Root
    # Test hook: RUSTIBITES_LAUNCHER_EXE replaces the viewer executable (and skips the build).
    $exe = $env:RUSTIBITES_LAUNCHER_EXE
    if (-not $exe) {
        $buildArgs = @("build")
        switch ($Profile) {
            "release" { $buildArgs += "--release" }
            "perf"    { $buildArgs += @("--profile", "perf") }
        }
        $buildArgs += @("-p", "bibites-view")
        & cargo @buildArgs | Out-Host
        if ($LASTEXITCODE -ne 0) { return $LASTEXITCODE }
        $dir = if ($Profile -eq "dev") { "debug" } else { $Profile }
        $exe = Join-Path $Root "target\$dir\rustibites-view.exe"
    }

    # Run the exe directly with stderr captured: the release exe is a windowed app
    # (no console), so without this a startup error would never reach the terminal.
    if ($Log) {
        New-Item -ItemType Directory -Force (Join-Path $Root "target") | Out-Null
        Write-Host "frame log -> $logFile"
        $errFile = $logFile
    } else {
        $errFile = [System.IO.Path]::GetTempFileName()
    }
    $argLine = ($viewerArgs | ForEach-Object { if ($_ -match "\s") { '"' + $_ + '"' } else { $_ } }) -join " "
    $proc = Start-Process -FilePath $exe -ArgumentList $argLine -WorkingDirectory $Root `
        -RedirectStandardError $errFile -PassThru -Wait
    $proc.WaitForExit()
    $code = $proc.ExitCode
    if ($code -ne 0) {
        Write-Host "error: the viewer exited with code $code." -ForegroundColor Red
        if (Test-Path -LiteralPath $errFile) {
            $tail = Get-Content -LiteralPath $errFile -Tail 20
            if ($tail) { Write-Host "viewer stderr (last lines of $errFile):" -ForegroundColor Red; $tail | ForEach-Object { Write-Host $_ } }
        }
    }
    if (-not $Log) { Remove-Item -LiteralPath $errFile -ErrorAction SilentlyContinue }
    return $code
}
