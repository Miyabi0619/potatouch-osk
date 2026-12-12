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
  [StructLayout(LayoutKind.Sequential)] public struct PT { public int X, Y; }
  [StructLayout(LayoutKind.Sequential)] public struct POINTER_INFO {
    public int pointerType; public uint pointerId; public uint frameId; public int pointerFlags;
    public IntPtr sourceDevice; public IntPtr hwndTarget; public PT ptPixelLocation; public PT ptHimetricLocation;
    public PT ptPixelLocationRaw; public PT ptHimetricLocationRaw; public uint dwTime; public uint historyCount;
    public int inputData; public uint dwKeyStates; public ulong PerformanceCount; public int ButtonChangeType; }
  [StructLayout(LayoutKind.Sequential)] public struct POINTER_TOUCH_INFO {
    public POINTER_INFO pointerInfo; public uint touchFlags; public uint touchMask; public RECT rcContact;
    public RECT rcContactRaw; public uint orientation; public uint pressure; }
  [DllImport("user32.dll", SetLastError=true)] public static extern bool InitializeTouchInjection(uint max, uint mode);
  [DllImport("user32.dll", SetLastError=true)] public static extern bool InjectTouchInput(uint count, [In] POINTER_TOUCH_INFO[] c);
  static POINTER_TOUCH_INFO cur;
  public static bool Touch(int x, int y, int flags) {
    cur = new POINTER_TOUCH_INFO();
    cur.pointerInfo.pointerType = 2; cur.pointerInfo.pointerId = 0; cur.pointerInfo.pointerFlags = flags;
    cur.pointerInfo.ptPixelLocation.X = x; cur.pointerInfo.ptPixelLocation.Y = y;
    cur.touchMask = 7; cur.orientation = 90; cur.pressure = 32000;
    cur.rcContact.L = x - 2; cur.rcContact.R = x + 2; cur.rcContact.T = y - 2; cur.rcContact.B = y + 2;
    return InjectTouchInput(1, new [] { cur });
  }
  [StructLayout(LayoutKind.Sequential, CharSet=CharSet.Unicode)] public struct DEVMODE {
    [MarshalAs(UnmanagedType.ByValTStr, SizeConst=32)] public string dmDeviceName;
    public short dmSpecVersion, dmDriverVersion, dmSize, dmDriverExtra; public int dmFields;
    public int dmPositionX, dmPositionY, dmDisplayOrientation, dmDisplayFixedOutput;
    public short dmColor, dmDuplex, dmYResolution, dmTTOption, dmCollate;
    [MarshalAs(UnmanagedType.ByValTStr, SizeConst=32)] public string dmFormName;
    public short dmLogPixels; public int dmBitsPerPel, dmPelsWidth, dmPelsHeight, dmDisplayFlags, dmDisplayFrequency;
    public int dmICMMethod, dmICMIntent, dmMediaType, dmDitherType, dmReserved1, dmReserved2, dmPanningWidth, dmPanningHeight; }
  [DllImport("user32.dll", CharSet=CharSet.Unicode)] public static extern bool EnumDisplaySettingsW(string d, int i, ref DEVMODE m);
  [DllImport("user32.dll", CharSet=CharSet.Unicode)] public static extern int ChangeDisplaySettingsW(ref DEVMODE m, int f);
  public static string SetBest() {
    var m = new DEVMODE(); m.dmSize = (short)Marshal.SizeOf(typeof(DEVMODE));
    DEVMODE best = m; int bw = 0, bh = 0; var modes = new StringBuilder();
    for (int i = 0; EnumDisplaySettingsW(null, i, ref m); i++) {
      if (m.dmPelsWidth == 1920 && m.dmPelsHeight == 1280) { best = m; bw = 1920; bh = 1280; break; }
      if (m.dmPelsWidth <= 1920 && m.dmPelsHeight <= 1280 && m.dmPelsWidth * m.dmPelsHeight > bw * bh) { best = m; bw = m.dmPelsWidth; bh = m.dmPelsHeight; }
    }
    if (bw == 0) return "no mode";
    best.dmFields = 0x80000 | 0x100000;
    return bw + "x" + bh + " -> " + ChangeDisplaySettingsW(ref best, 0);
  }
  public static string Text(IntPtr h) { var sb = new StringBuilder(4096); SendMessageW(h, 0x000D, (IntPtr)4096, sb); return sb.ToString(); }
}
"@

function Shot($name) {
  $w = [W]::GetSystemMetrics(0); $h = [W]::GetSystemMetrics(1)
  $bmp = New-Object System.Drawing.Bitmap $w, $h
  $g = [System.Drawing.Graphics]::FromImage($bmp)
  $g.CopyFromScreen(0, 0, 0, 0, $bmp.Size)
  $path = Join-Path $out "$name.png"
  $bmp.Save($path, [System.Drawing.Imaging.ImageFormat]::Png)
  $g.Dispose(); $bmp.Dispose()
  # Artifacts cannot be downloaded from where this is reviewed, so the PNG goes into the log.
  $b64 = [Convert]::ToBase64String([IO.File]::ReadAllBytes($path))
  Write-Host "SHOT-BEGIN $name"
  for ($i = 0; $i -lt $b64.Length; $i += 8000) { Write-Host ("SHOT " + $b64.Substring($i, [Math]::Min(8000, $b64.Length - $i))) }
  Write-Host "SHOT-END $name"
}
function Rect($h) { $r = New-Object W+RECT; [W]::GetWindowRect($h, [ref]$r) | Out-Null; return $r }
function RectText($r) { "($($r.L),$($r.T))-($($r.R),$($r.B)) size $($r.R-$r.L)x$($r.B-$r.T)" }
$script:touch = $false
$script:tx = 0; $script:ty = 0
function Down($x, $y) {
  if ($script:touch) {
    $script:tx = [int]$x; $script:ty = [int]$y
    if (-not [W]::Touch($script:tx, $script:ty, 0x10006)) { Log "touch down failed: $([Runtime.InteropServices.Marshal]::GetLastWin32Error())" }
  } else {
    [W]::SetCursorPos([int]$x, [int]$y) | Out-Null; Start-Sleep -Milliseconds 60; [W]::mouse_event(2, 0, 0, 0, [UIntPtr]::Zero)
  }
}
# Holds the current contact for $ms, sending touch updates so the contact stays alive.
function Hold($ms) {
  $end = (Get-Date).AddMilliseconds($ms)
  while ((Get-Date) -lt $end) {
    if ($script:touch) { [W]::Touch($script:tx, $script:ty, 0x20006) | Out-Null }
    Start-Sleep -Milliseconds 30
  }
}
function Up() {
  if ($script:touch) { [W]::Touch($script:tx, $script:ty, 0x40000) | Out-Null }
  else { [W]::mouse_event(4, 0, 0, 0, [UIntPtr]::Zero) }
}
function Click($x, $y) { Down $x $y; Hold 60; Up; Start-Sleep -Milliseconds 250 }
# Centre of a full-keyboard key given in quarter units (60 per row) and row index.
function FullKey($r, $units, $row) {
  $w = $r.R - $r.L; $h = $r.B - $r.T
  return @(($r.L + $w * $units / 60.0), ($r.T + $h * ($row + 0.5) / 6.0))
}

Log "display mode change (want 1920x1280): $([W]::SetBest())"
Start-Sleep -Seconds 2
$script:touch = [W]::InitializeTouchInjection(10, 3)
Log "touch injection: $($script:touch) (error $([Runtime.InteropServices.Marshal]::GetLastWin32Error()))"
Log "screen: $([W]::GetSystemMetrics(0))x$([W]::GetSystemMetrics(1))"
$wa = New-Object W+RECT; [W]::SystemParametersInfoW(0x30, 0, [ref]$wa, 0) | Out-Null
Log "work area: $(RectText $wa)"

$notepad = Start-Process notepad -PassThru
Start-Sleep -Seconds 2
$np = $notepad.MainWindowHandle
$edit = [W]::FindWindowExW($np, [IntPtr]::Zero, "Edit", [NullString]::Value)
if ($edit -eq [IntPtr]::Zero) { $edit = [W]::FindWindowExW($np, [IntPtr]::Zero, "RichEditD2DPT", [NullString]::Value) }
Log "notepad hwnd=$np edit=$edit"

$app = Start-Process ".\target\release\potatouch.exe" -PassThru
Start-Sleep -Seconds 2
$tray = [W]::FindWindowW("PotatouchTray", [NullString]::Value)
$kb = [W]::FindWindowW("PotatouchKeyboard", [NullString]::Value)
Log "tray=$tray keyboard=$kb running=$(-not $app.HasExited)"

# Tray left click (WM_APP+1 with WM_LBUTTONUP) shows the keyboard.
[W]::PostMessageW($tray, 0x8001, [IntPtr]::Zero, [IntPtr]0x0202) | Out-Null
Start-Sleep -Milliseconds 800
[W]::SetForegroundWindow($np) | Out-Null
Start-Sleep -Milliseconds 300
$flick = Rect $kb
Log "01 flick visible=$([W]::IsWindowVisible($kb)) rect=$(RectText $flick)"
Shot "01_flick"

# Flick keyboard: tap a key and flick another, to check touch input on the flick side.
$fw = $flick.R - $flick.L; $fh = $flick.B - $flick.T
Log "flick size ${fw}x${fh}"
$bar = 28
$kaX = $flick.L + $fw * 0.5; $kaY = $flick.T + $bar + ($fh - $bar) * 0.125
Click $kaX $kaY
# Flick left on か: down, slide 40 px left with updates, screenshot the guide, release.
Down $kaX $kaY; Hold 80
for ($d = 4; $d -le 40; $d += 4) { $script:tx = [int]($kaX - $d); if ($script:touch) { [W]::Touch($script:tx, $script:ty, 0x20006) | Out-Null } else { [W]::SetCursorPos($script:tx, $script:ty) | Out-Null }; Start-Sleep -Milliseconds 20 }
Hold 200
Shot "01b_flick_guide"
Up; Start-Sleep -Milliseconds 300
Log "01b notepad after tap か and flick-left か: [$([W]::Text($edit))] (expected [kaki] without a Japanese IME)"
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
[W]::SendMessageW($edit, 0x000C, [IntPtr]::Zero, (New-Object Text.StringBuilder "")) | Out-Null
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
Down $bs[0] $bs[1]; Hold 2000; Up; Start-Sleep -Milliseconds 300
Log "07 after holding BS 2 s: [$([W]::Text($edit))] length=$([W]::Text($edit).Length)"
# A short BS tap deletes exactly one character.
Click $one[0] $one[1]; Click $one[0] $one[1]
Click $bs[0] $bs[1]
Log "08 after 1 1 BS tap: [$([W]::Text($edit))] (expected one more char than before the 1 1)"
# Hold left arrow, then type z: z should land at the start.
$left = FullKey $full 42 5
Down $left[0] $left[1]; Hold 1500; Up; Start-Sleep -Milliseconds 200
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
