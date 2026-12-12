. (Join-Path $PSScriptRoot "lib.ps1")
Setup
$kl = StartKeylog
StartApp
Focus
# gboard_ja_flick (10 x 4): あa at (0,3) w2.
$abc = FlickKey 0 3 2 1 10 4
Click $abc[0] $abc[1]
Start-Sleep -Milliseconds 400
Shot "c01_english"
# gboard_en_lower (20 x 4): letters are 2 wide, space at (7,3) w4.
foreach ($x in 0, 2, 4, 6, 8, 10) { $k = FlickKey $x 0 2 1 20 4; Click $k[0] $k[1] }
Log "c1 typed: [$(TypedText)] (expected qwerty)"
$space = FlickKey 7 3 4 1 20 4
Click $space[0] $space[1]
Log "c2 space tap: [$(TypedText)] (expected 'qwerty ')"

# Long press space, then drag left 4 steps of 4 mm (about 15 px at 96 dpi).
$n = KeyCount
Down $space[0] $space[1]; Hold 700
for ($d = 3; $d -le 66; $d += 3) { MoveTo ($space[0] - $d) $space[1]; Start-Sleep -Milliseconds 25 }
Hold 300
Shot "c02_dragging"
Up; Start-Sleep -Milliseconds 300
Log "c3 long press + drag left 66 px: keys=[$(KeysSince $n)] text=[$(TypedText)] (expected four 37 = Left, no 32 and no new space)"
$z = FlickKey 3 2 2 1 20 4
Click $z[0] $z[1]
Log "c4 z after moving left: [$(TypedText)] (expected 'qwertz y' style: z four characters before the end)"

# Drag right 2 steps, then type x.
$n = KeyCount
Down $space[0] $space[1]; Hold 700
for ($d = 3; $d -le 33; $d += 3) { MoveTo ($space[0] + $d) $space[1]; Start-Sleep -Milliseconds 25 }
Hold 200; Up; Start-Sleep -Milliseconds 300
Log "c5 long press + drag right 33 px: keys=[$(KeysSince $n)] (expected two 39 = Right)"
$x = FlickKey 5 2 2 1 20 4
Click $x[0] $x[1]
Log "c6 x after moving right: [$(TypedText)]"

# Drag left then back to the start: the net move is zero.
$n = KeyCount
Down $space[0] $space[1]; Hold 700
for ($d = 3; $d -le 45; $d += 3) { MoveTo ($space[0] - $d) $space[1]; Start-Sleep -Milliseconds 25 }
for ($d = 45; $d -ge 0; $d -= 3) { MoveTo ($space[0] - $d) $space[1]; Start-Sleep -Milliseconds 25 }
Hold 200; Up; Start-Sleep -Milliseconds 300
Log "c7 drag left 45 px and back: keys=[$(KeysSince $n)] (expected three 37 then three 39)"
Shot "c03_done"
Log "app still running: $(-not $script:app.HasExited)"
Stop-Process -Id $script:app.Id -ErrorAction SilentlyContinue
Stop-Process -Id $kl.Id -ErrorAction SilentlyContinue
