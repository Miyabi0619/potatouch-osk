[Console]::OutputEncoding = [Text.Encoding]::UTF8
. (Join-Path $PSScriptRoot "lib.ps1")
Setup
$kl = StartKeylog
StartApp
Focus
# The converter loads its dictionary in the background at start-up.
Start-Sleep -Seconds 4
Log "window: $(RectText (Rect $script:kb)) bar=$(BarPx)"

# gboard_ja_flick: 10 x 4 grid.
$a = FlickKey 2 0 2 1 10 4
$ka = FlickKey 4 0 2 1 10 4
$sa = FlickKey 6 0 2 1 10 4
$bs = FlickKey 8 0 2 1 10 4
$space = FlickKey 8 2 2 1 10 4
$kogaki = FlickKey 2 3 2 1 10 4
$wa = FlickKey 4 3 2 1 10 4
$enter = FlickKey 8 3 2 1 10 4
$abc = FlickKey 0 3 2 1 10 4
$dist = [int](($ka[0] - $a[0]) * 0.7)

# c1: か ん し + 小゛゜ makes the reading かんじ; nothing reaches the app yet.
Click $ka[0] $ka[1]
Flick $wa 0 (-$dist)
Flick $sa (-$dist) 0
Click $kogaki[0] $kogaki[1]
Start-Sleep -Seconds 2
Log "c1 reading かんじ: text=[$(TypedText)] (expected empty: the reading stays on the keyboard)"
Shot "c01_strip"

# c2: 空白 picks the first candidate, Enter sends it.
Click $space[0] $space[1]
Start-Sleep -Milliseconds 300
Shot "c02_selected"
Click $enter[0] $enter[1]
Start-Sleep -Milliseconds 400
Log "c2 space + enter: text=[$(TypedText)] (expected the first candidate, e.g. 感じ)"

# c3: か, then tap the second strip cell (first candidate) on the bar.
Click $ka[0] $ka[1]
Start-Sleep -Seconds 1
Shot "c03_ka"
$r = Rect $script:kb; $bar = BarPx; $font = $bar * 0.5
$cell = [Math]::Max($font * 2.6, $font * 2.5)
Click ($r.L + $cell + $font * 1.5) ($r.T + $bar / 2)
Start-Sleep -Milliseconds 400
Log "c3 か + tap first candidate: text=[$(TypedText)] (expected one more word appended)"

# c4: あ い ⌫ then Enter sends the reading あ; a second Enter is a real Enter.
$before = TypedText
Click $a[0] $a[1]
Flick $a (-$dist) 0
Click $bs[0] $bs[1]
Start-Sleep -Milliseconds 300
Log "c4a あい + ⌫: text=[$(TypedText)] (expected unchanged: [$before])"
$n = KeyCount
Click $enter[0] $enter[1]
Start-Sleep -Milliseconds 300
Log "c4b enter: text=[$(TypedText)] keys=[$(KeysSince $n)] (expected あ appended, no key 13)"
$n = KeyCount
Click $enter[0] $enter[1]
Start-Sleep -Milliseconds 300
Log "c4c enter with no reading: keys=[$(KeysSince $n)] (expected 13)"

# c5: switching to English sends the open reading as typed.
Click $ka[0] $ka[1]
Start-Sleep -Milliseconds 300
Click $abc[0] $abc[1]
Start-Sleep -Milliseconds 400
Log "c5 か + あa: text=[$(TypedText)] (expected か appended)"
Shot "c04_english"

Log "app still running: $(-not $script:app.HasExited)"
Stop-Process -Id $script:app.Id -ErrorAction SilentlyContinue
Stop-Process -Id $kl.Id -ErrorAction SilentlyContinue
