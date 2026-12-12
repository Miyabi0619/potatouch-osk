. (Join-Path $PSScriptRoot "lib.ps1")
Setup
$kl = StartKeylog
StartApp
Focus
Shot "b01_flick"
# gboard_ja_flick: 10 x 4 grid. ↶ at (0,0) w2, か at (4,0) w2.
$undo = FlickKey 0 0 2 1 10 4
$ka = FlickKey 4 0 2 1 10 4

$n = KeyCount
Click $undo[0] $undo[1]
Start-Sleep -Milliseconds 300
Log "b1 ↶ with nothing pending: keys=[$(KeysSince $n)] text=[$(TypedText)] (expected key 28 = IMEConvert, no text)"

$n = KeyCount
Click $ka[0] $ka[1]
Click $ka[0] $ka[1]
Log "b2 か か: text=[$(TypedText)] keys=[$(KeysSince $n)] (expected text ki)"
$n = KeyCount
Click $undo[0] $undo[1]
Start-Sleep -Milliseconds 200
Log "b3 ↶ within the multi-tap timeout: text=[$(TypedText)] keys=[$(KeysSince $n)] (expected text ka, no 28)"
Start-Sleep -Milliseconds 1200
$n = KeyCount
Click $undo[0] $undo[1]
Start-Sleep -Milliseconds 300
Log "b4 ↶ after the timeout: text=[$(TypedText)] keys=[$(KeysSince $n)] (expected key 28, text unchanged)"
$n = KeyCount
Click $ka[0] $ka[1]
Start-Sleep -Milliseconds 300
Log "b5 か after reconversion: text=[$(TypedText)] (expected kaka: a new run, not a cycle)"
Shot "b02_done"
Log "app still running: $(-not $script:app.HasExited)"
Stop-Process -Id $script:app.Id -ErrorAction SilentlyContinue
Stop-Process -Id $kl.Id -ErrorAction SilentlyContinue
