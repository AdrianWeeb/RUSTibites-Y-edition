# SPEC-039 (D1): production code outside `ui/` must not write the capture canvas' 1920 / 1080 / 960 / 540 as a layout constant; a panel hangs from
# `ui::canvas_anchor::CanvasAnchor`. This counts those literals per file (before its first `#[cfg(test)]`, so test code is out) and compares them with
# `scripts/reference_constants.baseline`, the ones that are legitimate (reference-sized data, the CLI's fixed window, `relayout`'s own).
#
#   powershell -ExecutionPolicy Bypass -File scripts\reference_constants.ps1            # warn about files above their baseline
#   powershell -ExecutionPolicy Bypass -File scripts\reference_constants.ps1 -Update    # rewrite the baseline after reviewing the new ones

param(
    [switch]$Update
)

$root = Split-Path -Parent $PSScriptRoot
$src = Join-Path $root "crates\bibites-view\src"
$baselinePath = Join-Path $PSScriptRoot "reference_constants.baseline"
$pattern = '\b(1920|1080|960|540)(\.0)?\b'

$found = @{}
Get-ChildItem -Path $src -Recurse -Filter *.rs | ForEach-Object {
    $relative = $_.FullName.Substring($src.Length + 1).Replace('\', '/')
    if ($relative -like 'ui/*' -or $_.Name -match 'tests?\.rs$' -or $_.Name -match '_tests\.rs$') { return }
    $count = 0
    foreach ($line in Get-Content $_.FullName) {
        if ($line -match '^\s*#\[cfg\(test\)\]') { break }
        if ($line -match '^\s*//') { continue }
        $code = ($line -split '//')[0]
        $count += ([regex]::Matches($code, $pattern)).Count
    }
    if ($count -gt 0) { $found[$relative] = $count }
}

if ($Update) {
    $found.GetEnumerator() | Sort-Object Name | ForEach-Object { "$($_.Name)=$($_.Value)" } | Set-Content -Path $baselinePath -Encoding utf8
    Write-Host "baseline rewritten: $($found.Count) files"
    exit 0
}

$baseline = @{}
if (Test-Path $baselinePath) {
    Get-Content $baselinePath | Where-Object { $_ -match '=' } | ForEach-Object {
        $name, $value = $_ -split '=', 2
        $baseline[$name] = [int]$value
    }
}
$warned = 0
foreach ($entry in $found.GetEnumerator() | Sort-Object Name) {
    $allowed = if ($baseline.ContainsKey($entry.Name)) { $baseline[$entry.Name] } else { 0 }
    if ($entry.Value -gt $allowed) {
        Write-Warning "SPEC-039 D1: $($entry.Name) has $($entry.Value) literal(s) of 1920/1080/960/540 (baseline $allowed): anchor the panel with CanvasAnchor"
        $warned++
    }
}
if ($warned -eq 0) { Write-Host "reference constants: none above the baseline" }
exit 0
