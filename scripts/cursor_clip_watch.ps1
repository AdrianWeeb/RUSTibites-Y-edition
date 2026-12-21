# SPEC-057: watches whether something on the desktop frees the global cursor clip (issue #5).
# It confines the cursor to a rectangle, polls GetClipCursor every 20 ms and puts the clip back each time
# another program freed it. Run it with RUSTibites open (in front or behind another window):
#
#   powershell -ExecutionPolicy Bypass -File scripts\cursor_clip_watch.ps1 [-Seconds 10]
#
# Expected: resets=0. Before the fix, RUSTibites freed the clip every frame (about 240 resets in 8 s).
# The cursor stays confined to the rectangle while the script runs; it is freed at the end.

param([int]$Seconds = 10)
$ErrorActionPreference = 'Stop'
Add-Type @"
using System;
using System.Runtime.InteropServices;
public struct ClipRect { public int Left, Top, Right, Bottom; }
public static class ClipWatch {
  [DllImport("user32.dll")] public static extern bool ClipCursor(ref ClipRect r);
  [DllImport("user32.dll", EntryPoint = "ClipCursor")] public static extern bool FreeCursor(IntPtr r);
  [DllImport("user32.dll")] public static extern bool GetClipCursor(out ClipRect r);
}
"@
$want = New-Object ClipRect
$want.Left = 100; $want.Top = 100; $want.Right = 900; $want.Bottom = 700
$resets = 0
[void][ClipWatch]::ClipCursor([ref]$want)
try {
    $end = (Get-Date).AddSeconds($Seconds)
    while ((Get-Date) -lt $end) {
        Start-Sleep -Milliseconds 20
        $now = New-Object ClipRect
        [void][ClipWatch]::GetClipCursor([ref]$now)
        if ($now.Left -ne $want.Left -or $now.Top -ne $want.Top -or $now.Right -ne $want.Right -or $now.Bottom -ne $want.Bottom) {
            $resets++
            [void][ClipWatch]::ClipCursor([ref]$want)
        }
    }
} finally {
    [void][ClipWatch]::FreeCursor([IntPtr]::Zero)
}
"resets=$resets in $Seconds s"
