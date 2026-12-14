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


function Setup() {
  Log "display mode change (want 1920x1280): $([W]::SetBest())"
  Start-Sleep -Seconds 2
  $script:touch = [W]::InitializeTouchInjection(10, 3)
  Log "touch injection: $($script:touch)"
  Log "screen: $([W]::GetSystemMetrics(0))x$([W]::GetSystemMetrics(1))"
}
# A WinForms text box that logs every key it receives, used as the target app.
function StartKeylog() {
  $script:keyfile = Join-Path $out "keys.txt"
  $script:textfile = Join-Path $out "text.txt"
  $p = Start-Process pwsh -ArgumentList @("-NoProfile", "-File", (Join-Path $PSScriptRoot "keylog.ps1"), $script:keyfile, $script:textfile) -PassThru
  for ($i = 0; $i -lt 40; $i++) { Start-Sleep -Milliseconds 250; $h = [W]::FindWindowW([NullString]::Value, "keylog"); if ($h -ne [IntPtr]::Zero) { break } }
  $script:keylog = $h
  Log "keylog hwnd=$h"
  return $p
}
function Focus() { [W]::SetForegroundWindow($script:keylog) | Out-Null; Start-Sleep -Milliseconds 300 }
function Keys() { if (Test-Path $script:keyfile) { return ((Get-Content $script:keyfile) -join " ") } else { return "" } }
function TypedText() { if (Test-Path $script:textfile) { return (Get-Content $script:textfile -Raw) } else { return "" } }
function KeyCount() { if (Test-Path $script:keyfile) { return @(Get-Content $script:keyfile).Count } else { return 0 } }
function KeysSince($n) { if (Test-Path $script:keyfile) { return ((@(Get-Content $script:keyfile) | Select-Object -Skip $n) -join " ") } else { return "" } }
function StartApp() {
  $script:app = Start-Process (Resolve-Path ".\target\release\potatouch.exe") -PassThru
  Start-Sleep -Seconds 2
  $script:tray = [W]::FindWindowW("PotatouchTray", [NullString]::Value)
  $script:kb = [W]::FindWindowW("PotatouchKeyboard", [NullString]::Value)
  Log "tray=$($script:tray) keyboard=$($script:kb)"
  [W]::PostMessageW($script:tray, 0x8001, [IntPtr]::Zero, [IntPtr]0x0202) | Out-Null
  Start-Sleep -Milliseconds 800
}
# Height of the flick window's top bar: 36 of its 296 DIPs.
function BarPx() { $r = Rect $script:kb; return ($r.B - $r.T) * 36.0 / 296.0 }
# Centre of a flick-window key in custard grid units (cols x rows) below the bar.
function FlickKey($x, $y, $w, $h, $cols, $rows) {
  $r = Rect $script:kb; $bar = BarPx; $fw = $r.R - $r.L; $fh = $r.B - $r.T - $bar
  return @(($r.L + $fw * ($x + $w / 2.0) / $cols), ($r.T + $bar + $fh * ($y + $h / 2.0) / $rows))
}
# Flicks from $k (x, y) by ($dx, $dy) pixels.
function Flick($k, $dx, $dy) {
  Down $k[0] $k[1]; Hold 40
  MoveTo ($k[0] + $dx / 2) ($k[1] + $dy / 2); Hold 40
  MoveTo ($k[0] + $dx) ($k[1] + $dy); Hold 60
  Up; Start-Sleep -Milliseconds 250
}
function MoveTo($x, $y) {
  $script:tx = [int]$x; $script:ty = [int]$y
  if ($script:touch) { [W]::Touch($script:tx, $script:ty, 0x20006) | Out-Null } else { [W]::SetCursorPos($script:tx, $script:ty) | Out-Null }
}
