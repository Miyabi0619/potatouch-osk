. (Join-Path $PSScriptRoot "lib.ps1")
# Panel geometry in screen pixels, mirroring emoji::Geometry.
function Geo($kaomoji) {
  $r = Rect $script:kb
  $W = $r.R - $r.L; $H = $r.B - $r.T - 28; $T = $r.T + 28
  $strip = $H * 0.16; $bar = $H * 0.18; $cell = ($H - $strip - $bar) / 4.0
  $tw = if ($kaomoji) { $cell * 3 } else { $cell }
  $cols = [Math]::Max(1, [Math]::Floor($W / $tw))
  return @{ L = $r.L; T = $T; W = $W; H = $H; strip = $strip; bar = $bar; cell = $cell; cols = $cols; cw = $W / $cols }
}
function CellAt($g, $i) {
  $row = [Math]::Floor($i / $g.cols); $col = $i % $g.cols
  return @(($g.L + $g.cw * ($col + 0.5)), ($g.T + $g.strip + $g.cell * ($row + 0.5)))
}
function CatAt($g, $i, $n) { return @(($g.L + $g.W / $n * ($i + 0.5)), ($g.T + $g.strip / 2)) }
function BarAt($g, $b) {
  $w = @(1.5, 1, 1, 1, 1.5); $x = 0; for ($k = 0; $k -lt $b; $k++) { $x += $w[$k] }
  return @(($g.L + $g.W * ($x + $w[$b] / 2) / 6.0), ($g.T + $g.H - $g.bar / 2))
}
function Hex($s) { if (-not $s) { return "" }; return (($s.EnumerateRunes() | ForEach-Object { "U+{0:X}" -f $_.Value }) -join " ") }
function TapAt($p) { Click $p[0] $p[1]; Start-Sleep -Milliseconds 150 }

Setup
$kl = StartKeylog
StartApp
Focus
Shot "e00_flick"
$emoji = FlickKey 1 2 1 1 10 4
TapAt $emoji
Start-Sleep -Milliseconds 400
$g = Geo $false
Log "geometry: cols=$($g.cols) cell=$($g.cell) W=$($g.W) H=$($g.H)"
Shot "e01_emoji_page"

TapAt (CellAt $g 0)
Log "e1 tap first smiley: [$(Hex (TypedText))] (expected U+1F600)"

# Drag the grid up by two rows: nothing is typed and the view scrolls.
$before = TypedText
$start = CellAt $g ($g.cols + 1)
Down $start[0] $start[1]; Hold 80
$dist = $g.cell * 2
for ($d = 4; $d -le $dist; $d += 4) { MoveTo $start[0] ($start[1] - $d) ; Start-Sleep -Milliseconds 20 }
MoveTo $start[0] ($start[1] - $dist); Hold 100; Up; Start-Sleep -Milliseconds 300
Log "e2 scroll drag typed nothing: $((TypedText) -eq $before)"
Shot "e02_scrolled"
TapAt (CellAt $g 0)
Log "e3 tap top-left after scrolling two rows: [$(Hex (TypedText))] (expected item $(2 * $g.cols) of the smileys appended)"

# Food category, first item.
TapAt (CatAt $g 4 10)
TapAt (CellAt $g 0)
Log "e4 food first item: [$(Hex (TypedText))] (expected U+1F347 appended)"
TapAt (CatAt $g 0 10)
Shot "e03_recents"

# Kaomoji page.
TapAt (BarAt $g 2)
$gk = Geo $true
Log "kaomoji cols=$($gk.cols)"
TapAt (CellAt $gk 0)
Log "e5 kaomoji: [$(TypedText)] (expected (^^) appended)"
Shot "e04_kaomoji"

# Symbol page.
TapAt (BarAt $g 3)
TapAt (CellAt $g 1)
Log "e6 symbol 1?# second: [$(TypedText)] (expected ? appended)"
TapAt (CatAt $g 7 8)
TapAt (CellAt $g 0)
Log "e7 full-width first: [$(TypedText)] (expected U+FF10 appended: [$(Hex (TypedText))])"
Shot "e05_symbol"

# BackSpace on the bar.
$n = KeyCount
TapAt (BarAt $g 4)
Log "e8 backspace: keys=[$(KeysSince $n)] text=[$(TypedText)] (expected 8, last character removed)"

# Back to the keyboard.
TapAt (BarAt $g 0)
Shot "e06_back_to_keys"
$a = FlickKey 2 0 2 1 10 4
TapAt $a
Log "e9 あ key after going back: [$(TypedText)] (expected a appended; the runner has no Japanese IME)"

# Hide: recents are written. Show again and reopen the panel: it starts on the recents.
[W]::PostMessageW($script:tray, 0x8001, [IntPtr]::Zero, [IntPtr]0x0202) | Out-Null
Start-Sleep -Milliseconds 800
$recent = Join-Path $env:APPDATA "potatouch\recent.txt"
if (Test-Path $recent) {
  foreach ($line in Get-Content $recent -Encoding utf8) { Log "recent.txt: [$line] $(Hex $line)" }
} else { Log "recent.txt missing" }
[W]::PostMessageW($script:tray, 0x8001, [IntPtr]::Zero, [IntPtr]0x0202) | Out-Null
Start-Sleep -Milliseconds 800
Focus
TapAt $emoji
Start-Sleep -Milliseconds 300
Shot "e07_reopened"
Log "app still running: $(-not $script:app.HasExited)"
Stop-Process -Id $script:app.Id -ErrorAction SilentlyContinue
Stop-Process -Id $kl.Id -ErrorAction SilentlyContinue
