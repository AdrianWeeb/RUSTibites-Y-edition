# Shared by play.ps1 and debug.ps1 (SPEC-042 D4). Not meant to be run on its own.

function Invoke-RustibitesViewer {
    param(
        [Parameter(Mandatory)][ValidateSet("release", "perf", "dev")][string]$Profile,
        [string]$Save,
        [switch]$FastMath,
        [switch]$Log,
        [switch]$SimThread,
        [switch]$DryRun,
        [string]$Root,
        # SPEC-046 D4: close the viewer after this many seconds (0 = wait for the user) and write the frame log to -LogPath.
        [int]$Seconds = 0,
        [string]$LogPath,
        # SPEC-046 D6: the time speed the window starts at (`--speed`; 0 = the viewer's default, x1).
        [double]$Speed = 0,
        # SPEC-046 D5 (debugging, --sim-thread): the worker builds no snapshots / pins itself to this logical CPU (-1 = leave it to the OS).
        [switch]$NoPublish,
        [switch]$FollowFirst,
        [int]$PinCpu = -1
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
    if ($FollowFirst) { $viewerArgs += "--follow-first" }
    else { Remove-Item Env:\RUSTIBITES_SIM_THREAD -ErrorAction SilentlyContinue }
    if ($Speed -gt 0) { $viewerArgs += @("--speed", $Speed.ToString([System.Globalization.CultureInfo]::InvariantCulture)) }
    if ($NoPublish) { $env:RUSTIBITES_DEBUG_NO_PUBLISH = "1" } else { Remove-Item Env:\RUSTIBITES_DEBUG_NO_PUBLISH -ErrorAction SilentlyContinue }
    if ($PinCpu -ge 0) { $env:RUSTIBITES_DEBUG_PIN_CPU = "$PinCpu" } else { Remove-Item Env:\RUSTIBITES_DEBUG_PIN_CPU -ErrorAction SilentlyContinue }
    if ($Save) { $viewerArgs += $Save }
    $cargoArgs += $viewerArgs

    $logFile = $null
    if ($Log) {
        $env:RUSTIBITES_LOG_FRAMES = "1"
        $stamp = Get-Date -Format "yyyyMMdd-HHmmss"
        $logFile = if ($LogPath) { $LogPath } else { Join-Path $Root "target\frames-$Profile-$stamp.log" }
    } else {
        Remove-Item Env:\RUSTIBITES_LOG_FRAMES -ErrorAction SilentlyContinue
    }

    $flags = @("profile=$Profile", "threads=0 (all cores)", $(if ($SimThread) { "ticks=simulation thread (--sim-thread)" } else { "ticks=default (no --sim-thread)" }))
    if ($FastMath) { $flags += "fast-math=ON" }
    if ($Speed -gt 0) { $flags += "speed=x$Speed" }
    if ($NoPublish) { $flags += "debug: no snapshots" }
    if ($PinCpu -ge 0) { $flags += "debug: pin cpu $PinCpu" }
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
        Write-Host ("dry-run: RUSTIBITES_DEBUG_NO_PUBLISH=" + $(if ($NoPublish) { "1" } else { "<unset>" }))
        Write-Host ("dry-run: RUSTIBITES_DEBUG_PIN_CPU=" + $(if ($PinCpu -ge 0) { "$PinCpu" } else { "<unset>" }))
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
        New-Item -ItemType Directory -Force (Split-Path -Parent $logFile) | Out-Null
        Write-Host "frame log -> $logFile"
        $errFile = $logFile
    } else {
        $errFile = [System.IO.Path]::GetTempFileName()
    }
    $argLine = ($viewerArgs | ForEach-Object { if ($_ -match "\s") { '"' + $_ + '"' } else { $_ } }) -join " "
    $timedOut = $false
    if ($Seconds -gt 0) {
        $proc = Start-Process -FilePath $exe -ArgumentList $argLine -WorkingDirectory $Root `
            -RedirectStandardError $errFile -PassThru
        if (-not $proc.WaitForExit($Seconds * 1000)) {
            $timedOut = $true
            # Ask the window to close, then force it if it does not.
            [void]$proc.CloseMainWindow()
            if (-not $proc.WaitForExit(5000)) { $proc.Kill(); $proc.WaitForExit() }
        }
    } else {
        $proc = Start-Process -FilePath $exe -ArgumentList $argLine -WorkingDirectory $Root `
            -RedirectStandardError $errFile -PassThru -Wait
        $proc.WaitForExit()
    }
    # A viewer closed on purpose at the end of its time is not an error.
    $code = if ($timedOut) { 0 } else { $proc.ExitCode }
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
