$ErrorActionPreference = "Stop"
$out = Join-Path (Get-Location) "gui-out"
New-Item -ItemType Directory -Force $out | Out-Null
$log = Join-Path $out "results.txt"
function Log($m) { Write-Host $m; Add-Content -Path $log -Value $m -Encoding utf8 }

Add-Type -AssemblyName System.Drawing
Add-Type @"
using System;
using System.Text;
using System.Runtime.InteropServices;
public static class W {
  [StructLayout(LayoutKind.Sequential)] public struct RECT { public int L, T, R, B; }
  [DllImport("user32.dll", CharSet=CharSet.Unicode)] public static extern IntPtr FindWindowW(string c, string n);
  [DllImport("user32.dll", CharSet=CharSet.Unicode)] public static extern IntPtr FindWindowExW(IntPtr p, IntPtr a, string c, string n);
  [DllImport("user32.dll")] public static extern bool PostMessageW(IntPtr h, uint m, IntPtr w, IntPtr l);
  [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr h, out RECT r);
  [DllImport("user32.dll")] public static extern bool IsWindowVisible(IntPtr h);
  [DllImport("user32.dll")] public static extern bool SetCursorPos(int x, int y);
  [DllImport("user32.dll")] public static extern void mouse_event(uint f, int x, int y, uint d, UIntPtr e);
  [DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr h);
  [DllImport("user32.dll")] public static extern IntPtr GetForegroundWindow();
  [DllImport("user32.dll", CharSet=CharSet.Unicode)] public static extern IntPtr SendMessageW(IntPtr h, uint m, IntPtr w, StringBuilder l);
  [DllImport("user32.dll")] public static extern bool SystemParametersInfoW(uint a, uint b, out RECT r, uint c);
  [DllImport("user32.dll")] public static extern int GetSystemMetrics(int i);
  public static string Text(IntPtr h) { var sb = new StringBuilder(4096); SendMessageW(h, 0x000D, (IntPtr)4096, sb); return sb.ToString(); }
}
"@

function Shot($name) {
  $w = [W]::GetSystemMetrics(0); $h = [W]::GetSystemMetrics(1)
  $bmp = New-Object System.Drawing.Bitmap $w, $h
  $g = [System.Drawing.Graphics]::FromImage($bmp)
  $g.CopyFromScreen(0, 0, 0, 0, $bmp.Size)
  $bmp.Save((Join-Path $out "$name.png"), [System.Drawing.Imaging.ImageFormat]::Png)
  $g.Dispose(); $bmp.Dispose()
}
function Rect($h) { $r = New-Object W+RECT; [W]::GetWindowRect($h, [ref]$r) | Out-Null; return $r }
function RectText($r) { "($($r.L),$($r.T))-($($r.R),$($r.B)) size $($r.R-$r.L)x$($r.B-$r.T)" }
function Down($x, $y) { [W]::SetCursorPos([int]$x, [int]$y) | Out-Null; Start-Sleep -Milliseconds 60; [W]::mouse_event(2, 0, 0, 0, [UIntPtr]::Zero) }
function Up() { [W]::mouse_event(4, 0, 0, 0, [UIntPtr]::Zero) }
function Click($x, $y) { Down $x $y; Start-Sleep -Milliseconds 60; Up; Start-Sleep -Milliseconds 250 }
# Centre of a full-keyboard key given in quarter units (60 per row) and row index.
function FullKey($r, $units, $row) {
  $w = $r.R - $r.L; $h = $r.B - $r.T
  return @(($r.L + $w * $units / 60.0), ($r.T + $h * ($row + 0.5) / 6.0))
}

Log "screen: $([W]::GetSystemMetrics(0))x$([W]::GetSystemMetrics(1))"
$wa = New-Object W+RECT; [W]::SystemParametersInfoW(0x30, 0, [ref]$wa, 0) | Out-Null
Log "work area: $(RectText $wa)"

$notepad = Start-Process notepad -PassThru
Start-Sleep -Seconds 2
$np = $notepad.MainWindowHandle
$edit = [W]::FindWindowExW($np, [IntPtr]::Zero, "Edit", $null)
if ($edit -eq [IntPtr]::Zero) { $edit = [W]::FindWindowExW($np, [IntPtr]::Zero, "RichEditD2DPT", $null) }
Log "notepad hwnd=$np edit=$edit"

$app = Start-Process ".\target\release\potatouch.exe" -PassThru
Start-Sleep -Seconds 2
$tray = [W]::FindWindowW("PotatouchTray", $null)
$kb = [W]::FindWindowW("PotatouchKeyboard", $null)
Log "tray=$tray keyboard=$kb running=$(-not $app.HasExited)"

# Tray left click (WM_APP+1 with WM_LBUTTONUP) shows the keyboard.
[W]::PostMessageW($tray, 0x8001, [IntPtr]::Zero, [IntPtr]0x0202) | Out-Null
Start-Sleep -Milliseconds 800
[W]::SetForegroundWindow($np) | Out-Null
Start-Sleep -Milliseconds 300
$flick = Rect $kb
Log "01 flick visible=$([W]::IsWindowVisible($kb)) rect=$(RectText $flick)"
Shot "01_flick"

# Keyboard button at the left end of the 28 px drag bar.
Click ($flick.L + 18) ($flick.T + 14)
Start-Sleep -Milliseconds 500
$full = Rect $kb
Log "02 after keyboard button: rect=$(RectText $full)"
Log "   expected docked: left=$($wa.L) right=$($wa.R) bottom=$($wa.B) height=$([math]::Round(($wa.B-$wa.T)*0.4))"
Shot "02_full"

$shift = FullKey $full 4 4
Click $shift[0] $shift[1]
Shot "03_shift_once"
Click $shift[0] $shift[1]
Shot "04_shift_locked"

[W]::SetForegroundWindow($np) | Out-Null
Start-Sleep -Milliseconds 300
Log "foreground is notepad: $([W]::GetForegroundWindow() -eq $np)"
# Shift locked: A twice, then unlock and type b.
$a = FullKey $full 9 3
Click $a[0] $a[1]; Click $a[0] $a[1]
Click $shift[0] $shift[1]
$b = FullKey $full 26 4
Click $b[0] $b[1]
# Shift once + 1 -> "!", then 1 -> "1".
Click $shift[0] $shift[1]
$one = FullKey $full 6 1
Click $one[0] $one[1]; Click $one[0] $one[1]
Start-Sleep -Milliseconds 300
Log "05 notepad text after AA, shift off, b, shift once 1 1: [$([W]::Text($edit))] (expected [AAb!1])"
Shot "05_typed"

# Type 20 x, then hold BS for 2 s: 400 ms start + 60 ms repeat should clear everything.
$x = FullKey $full 13 4
for ($i = 0; $i -lt 20; $i++) { Click $x[0] $x[1] }
Log "06 before hold: length=$([W]::Text($edit).Length)"
$bs = FullKey $full 58 1
Down $bs[0] $bs[1]; Start-Sleep -Milliseconds 2000; Up; Start-Sleep -Milliseconds 300
Log "07 after holding BS 2 s: [$([W]::Text($edit))] length=$([W]::Text($edit).Length)"
# A short BS tap deletes exactly one character.
Click $one[0] $one[1]; Click $one[0] $one[1]
Click $bs[0] $bs[1]
Log "08 after 1 1 BS tap: [$([W]::Text($edit))] (expected one more char than before the 1 1)"
# Hold left arrow, then type z: z should land at the start.
$left = FullKey $full 42 5
Down $left[0] $left[1]; Start-Sleep -Milliseconds 1500; Up; Start-Sleep -Milliseconds 200
$z = FullKey $full 9 4
Click $z[0] $z[1]
Log "09 after holding left and typing z: [$([W]::Text($edit))]"

# Back to flick.
$back = FullKey $full 58 5
Click $back[0] $back[1]
Start-Sleep -Milliseconds 500
$again = Rect $kb
Log "10 after flick key: rect=$(RectText $again) (flick before: $(RectText $flick))"
Shot "06_back_to_flick"

# Toggle hide via tray, then show again: mode should stay flick.
[W]::PostMessageW($tray, 0x8001, [IntPtr]::Zero, [IntPtr]0x0202) | Out-Null
Start-Sleep -Milliseconds 400
Log "11 after tray click: visible=$([W]::IsWindowVisible($kb))"
$cfg = Join-Path $env:APPDATA "potatouch\config.toml"
if (Test-Path $cfg) { Log "config.toml:"; Get-Content $cfg | ForEach-Object { Log "  $_" } }
Log "app still running: $(-not $app.HasExited)"
Stop-Process -Id $app.Id -ErrorAction SilentlyContinue
Stop-Process -Id $notepad.Id -ErrorAction SilentlyContinue
