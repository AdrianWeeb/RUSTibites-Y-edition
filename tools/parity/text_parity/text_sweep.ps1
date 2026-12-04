# usage: ui_sweep.ps1 <exe> <tag>   -> renders every menu_ui reference session, prints mean diff and text-ink ratio per session
param([string]$Exe, [string]$Tag)
$py = if ($env:PYTHON) { $env:PYTHON } else { "python" }
$black = if ($env:BLACK_PNG) { $env:BLACK_PNG } else { Join-Path ([System.IO.Path]::GetTempPath()) "black.png" }
$refdir = "Z:\RUSTibites\assets\game\reference\functional_ui_native\menu_ui"
New-Item -ItemType Directory -Force "C:\Temp\sweep_$Tag" | Out-Null
Set-Location Z:\RUSTibites
$names = Get-ChildItem $refdir -Filter "*_ui_on_black_1920x1080.png" | ForEach-Object { $_.Name -replace '_ui_on_black_1920x1080.png$', '' }
foreach ($s in $names) {
    $out = "C:\Temp\sweep_$Tag\$s.png"
    & $Exe --ui-session $s --ui-background $black --width 1920 --height 1080 --screenshot $out 2>&1 | Out-Null
    if (-not (Test-Path $out)) { "$s : no render"; continue }
    $ref = "$refdir\${s}_ui_on_black_1920x1080.png"
    $r = & $py -X utf8 C:\Temp\sweep_one.py $out $ref
    "$s : $r"
}
