# SPEC-046 D4: parses the per-second frame logs (RUSTIBITES_LOG_FRAMES=1) and summarises the cost per tick of each run.
# Pure functions, no launching: dot-sourced by tick_cost_runs.ps1 and by the tests. Not meant to be run on its own.

# A run is "high level" when its cost per tick exceeds this many times the median of the other runs (SPEC-046 D4).
$script:HighLevelFactor = 1.4
$script:MinRuns = 1
$script:MaxRuns = 16

function Test-TickCostRunCount {
    param([int]$Runs)
    return ($Runs -ge $script:MinRuns -and $Runs -le $script:MaxRuns)
}

function Get-TickCostMedian {
    param([double[]]$Values)
    if (-not $Values -or $Values.Count -eq 0) { return $null }
    $sorted = @($Values | Sort-Object)
    $mid = [int][math]::Floor($sorted.Count / 2)
    if ($sorted.Count % 2 -eq 1) { return $sorted[$mid] }
    return ($sorted[$mid - 1] + $sorted[$mid]) / 2.0
}

# Reads one log. Lines without the SPEC-046 `ticker:` field, or with no ticks in the second, are skipped (counted in Skipped).
function Read-TickCostLog {
    param([Parameter(Mandatory)][string]$Path)
    $result = [pscustomobject]@{
        Path = $Path; Samples = @(); Skipped = 0; Missing = $false
    }
    if (-not (Test-Path -LiteralPath $Path)) { $result.Missing = $true; return $result }
    $inv = [System.Globalization.CultureInfo]::InvariantCulture
    $samples = New-Object System.Collections.Generic.List[object]
    foreach ($line in Get-Content -LiteralPath $Path -ErrorAction SilentlyContinue) {
        if ($line -notmatch 'ticker: (\d+) ticks, ([\d.]+) ms/tick, ') { 
            if ($line -match '^frame log:') { $result.Skipped++ }
            continue
        }
        $ticks = [int64]$Matches[1]
        $ms = [double]::Parse($Matches[2], $inv)
        if ($ticks -le 0) { $result.Skipped++; continue }
        $cpu = $null; $class = $null
        if ($line -match 'ticker: [^|]*?cpu (\d+) \(([A-Za-z?]+)\)') { $cpu = [int]$Matches[1]; $class = $Matches[2] }
        $bibites = 0
        if ($line -match '(\d+) bibites') { $bibites = [int]$Matches[1] }
        $tuner = 'n/a'
        if ($line -match 'tuner: now ([^,\s|]+)') { $tuner = $Matches[1] }
        $route = 'n/a'
        if ($line -match 'route ([\w-]+):') { $route = $Matches[1] }
        $phases = @{}
        if ($line -match 'phases ms/tick: ([^|]+)') {
            foreach ($part in ($Matches[1] -split ',')) {
                if ($part.Trim() -match '^([\w-]+) ([\d.]+)$') { $phases[$Matches[1]] = [double]::Parse($Matches[2], $inv) }
            }
        }
        $samples.Add([pscustomobject]@{
            Ticks = $ticks; MsPerTick = $ms; Cpu = $cpu; Class = $class
            Bibites = $bibites; Tuner = $tuner; Route = $route; Phases = $phases
        })
    }
    $result.Samples = $samples.ToArray()
    return $result
}

# One summary object per log (tick-weighted means over its seconds).
function Get-TickCostRunSummary {
    param([Parameter(Mandatory)][string]$Path, [string]$Name)
    if (-not $Name) { $Name = [System.IO.Path]::GetFileNameWithoutExtension($Path) }
    $log = Read-TickCostLog -Path $Path
    $s = $log.Samples
    $summary = [pscustomobject]@{
        Name = $Name; Path = $Path; Seconds = $s.Count; Ticks = [int64]0
        UsPerTick = $null; UsPerTickPerBibite = $null; Route = 'n/a'
        Core = 'n/a'; CoreClass = 'n/a'; Tuner = 'n/a'; TunerShare = 0.0
        TopPhases = @(); HighLevel = $false; VsMedian = $null; Note = ''
    }
    if ($log.Missing) { $summary.Note = 'log missing'; return $summary }
    if ($s.Count -eq 0) { $summary.Note = 'no ticker line (log empty or without SPEC-046 fields)'; return $summary }

    $ticks = [int64]($s | Measure-Object Ticks -Sum).Sum
    $ms = 0.0; $bibTicks = 0.0
    foreach ($x in $s) { $ms += $x.Ticks * $x.MsPerTick; $bibTicks += [double]$x.Ticks * $x.Bibites }
    $summary.Ticks = $ticks
    $summary.UsPerTick = $ms * 1000.0 / $ticks
    if ($bibTicks -gt 0) { $summary.UsPerTickPerBibite = $ms * 1000.0 / $bibTicks }
    $summary.Route = ($s | Group-Object Route | Sort-Object Count -Descending | Select-Object -First 1).Name

    $cpus = @($s | Where-Object { $null -ne $_.Cpu })
    if ($cpus.Count -gt 0) {
        $top = $cpus | Group-Object { "$($_.Cpu) ($($_.Class))" } | Sort-Object Count -Descending | Select-Object -First 1
        $summary.Core = $top.Name
        $classes = @($cpus | Group-Object Class | Sort-Object Count -Descending |
            ForEach-Object { "$($_.Name) $([math]::Round(100.0 * $_.Count / $cpus.Count))%" })
        $summary.CoreClass = $classes -join ', '
    }
    $tunerTop = $s | Group-Object Tuner | Sort-Object Count -Descending | Select-Object -First 1
    $summary.Tuner = $tunerTop.Name
    $summary.TunerShare = $tunerTop.Count / [double]$s.Count

    $sum = @{}
    foreach ($x in $s) { foreach ($k in $x.Phases.Keys) { $sum[$k] = [double]$sum[$k] + $x.Ticks * $x.Phases[$k] } }
    $summary.TopPhases = @($sum.GetEnumerator() | Sort-Object Value -Descending | Select-Object -First 3 |
        ForEach-Object { [pscustomobject]@{ Phase = $_.Key; MsPerTick = $_.Value / $ticks } })
    return $summary
}

# Summaries of several runs, with the high-level mark: cost per tick above 1.4x the median of the OTHER runs.
function Get-TickCostSummary {
    param([Parameter(Mandatory)][string[]]$Paths)
    $runs = @(for ($i = 0; $i -lt $Paths.Count; $i++) { Get-TickCostRunSummary -Path $Paths[$i] -Name ("run {0:D2}" -f ($i + 1)) })
    for ($i = 0; $i -lt $runs.Count; $i++) {
        if ($null -eq $runs[$i].UsPerTick) { continue }
        $others = @(for ($j = 0; $j -lt $runs.Count; $j++) { if ($j -ne $i -and $null -ne $runs[$j].UsPerTick) { $runs[$j].UsPerTick } })
        if ($others.Count -eq 0) { continue }
        $median = Get-TickCostMedian -Values $others
        if ($median -gt 0) {
            $runs[$i].VsMedian = $runs[$i].UsPerTick / $median
            $runs[$i].HighLevel = $runs[$i].UsPerTick -gt ($script:HighLevelFactor * $median)
        }
    }
    return $runs
}

function Format-TickCostSummary {
    param([Parameter(Mandatory)][object[]]$Runs)
    $inv = [System.Globalization.CultureInfo]::InvariantCulture
    foreach ($r in $Runs) {
        if ($null -eq $r.UsPerTick) { "{0}: n/a ({1})" -f $r.Name, $r.Note; continue }
        $phases = ($r.TopPhases | ForEach-Object { "{0} {1}" -f $_.Phase, $_.MsPerTick.ToString("0.000", $inv) }) -join ', '
        $perBibite = if ($null -ne $r.UsPerTickPerBibite) { $r.UsPerTickPerBibite.ToString("0.00", $inv) } else { 'n/a' }
        $vs = if ($null -ne $r.VsMedian) { " ({0}x the median of the others)" -f $r.VsMedian.ToString("0.00", $inv) } else { '' }
        $mark = if ($r.HighLevel) { '  <== HIGH LEVEL' } else { '' }
        "{0}: {1} us/tick{2}, {3} us/tick/bibite, {4} ticks over {5} s | route {6} | ticker cpu {7} [{8}] | tuner {9} ({10}% of the seconds) | top phases ms/tick: {11}{12}" -f `
            $r.Name, $r.UsPerTick.ToString("0.0", $inv), $vs, $perBibite, $r.Ticks, $r.Seconds, $r.Route, $r.Core, $r.CoreClass, `
            $r.Tuner, [math]::Round(100.0 * $r.TunerShare), $phases, $mark
    }
}
