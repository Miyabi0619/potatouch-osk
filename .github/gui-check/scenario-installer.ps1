$ErrorActionPreference = "Stop"
$out = Join-Path (Get-Location) "gui-out"
New-Item -ItemType Directory -Force $out | Out-Null
function Log($m) { Write-Host $m }
$run = "HKCU:\Software\Microsoft\Windows\CurrentVersion\Run"
$appDir = Join-Path $env:LOCALAPPDATA "Programs\potatouch"
$uninstKey = "HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\{2F6C1B7A-3E4D-4A9B-8C5F-6D1E2A7B9C3D}_is1"
$shortcut = Join-Path $env:APPDATA "Microsoft\Windows\Start Menu\Programs\potatouch.lnk"
function RunValue() { (Get-ItemProperty -Path $run -Name potatouch -ErrorAction SilentlyContinue).potatouch }
function State($tag) {
  Log "$tag exe=$(Test-Path (Join-Path $appDir 'potatouch.exe')) uninstaller=$(Test-Path (Join-Path $appDir 'unins000.exe')) shortcut=$(Test-Path $shortcut) uninstall-entry=$(Test-Path $uninstKey) run=[$(RunValue)] running=$([bool](Get-Process potatouch -ErrorAction SilentlyContinue))"
}
$setup = Get-ChildItem dist\potatouch-setup-*.exe | Select-Object -First 1
Log "setup: $($setup.Name) $([math]::Round($setup.Length / 1KB, 1)) KB"

# 1. Silent install with the default tasks (auto-start on).
$p = Start-Process $setup.FullName -ArgumentList "/VERYSILENT", "/SUPPRESSMSGBOXES", "/NORESTART", "/LOG=$out\install1.log" -PassThru -Wait
Log "i1 install exit=$($p.ExitCode)"
State "i1 after install:"
if ($uninstKey -and (Test-Path $uninstKey)) { $e = Get-ItemProperty $uninstKey; Log "   DisplayName=$($e.DisplayName) DisplayVersion=$($e.DisplayVersion) Publisher=$($e.Publisher)" }

# 2. The installed exe starts and creates its windows.
$app = Start-Process (Join-Path $appDir "potatouch.exe") -PassThru
Start-Sleep -Seconds 2
Add-Type @"
using System; using System.Runtime.InteropServices;
public static class U { [DllImport("user32.dll", CharSet=CharSet.Unicode)] public static extern IntPtr FindWindowW(string c, string n); }
"@
Log "i2 installed exe running=$(-not $app.HasExited) tray=$([U]::FindWindowW('PotatouchTray', [NullString]::Value))"

# 3. Reinstall over the running app (upgrade path): setup closes it first.
$p = Start-Process $setup.FullName -ArgumentList "/VERYSILENT", "/SUPPRESSMSGBOXES", "/NORESTART", "/LOG=$out\install2.log" -PassThru -Wait
Log "i3 reinstall over running app exit=$($p.ExitCode)"
State "i3 after reinstall:"

# 4. Silent uninstall.
Start-Process (Join-Path $appDir "potatouch.exe") | Out-Null
Start-Sleep -Seconds 2
$p = Start-Process (Join-Path $appDir "unins000.exe") -ArgumentList "/VERYSILENT", "/SUPPRESSMSGBOXES", "/NORESTART" -PassThru -Wait
Start-Sleep -Seconds 3
Log "i4 uninstall exit=$($p.ExitCode)"
State "i4 after uninstall:"
Log "   app folder left=$(Test-Path $appDir)"

# 5. Install without auto-start, then turn it on the way the app's settings do, then uninstall.
$p = Start-Process $setup.FullName -ArgumentList "/VERYSILENT", "/SUPPRESSMSGBOXES", "/NORESTART", "/MERGETASKS=!startup" -PassThru -Wait
State "i5 install without startup task:"
Set-ItemProperty -Path $run -Name potatouch -Value ('"' + (Join-Path $appDir "potatouch.exe") + '"')
State "i5 after the app's own setting turns auto-start on:"
$p = Start-Process (Join-Path $appDir "unins000.exe") -ArgumentList "/VERYSILENT", "/SUPPRESSMSGBOXES", "/NORESTART" -PassThru -Wait
Start-Sleep -Seconds 3
State "i5 after uninstall:"
