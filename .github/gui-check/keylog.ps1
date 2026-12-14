param($keyfile, $textfile)
Add-Type -AssemblyName System.Windows.Forms
$form = New-Object System.Windows.Forms.Form
$form.Text = "keylog"; $form.Width = 900; $form.Height = 300; $form.StartPosition = "Manual"; $form.Left = 50; $form.Top = 50
$form.KeyPreview = $true
$box = New-Object System.Windows.Forms.TextBox
$box.Multiline = $true; $box.Dock = "Fill"; $box.Font = New-Object System.Drawing.Font("Consolas", 20)
$form.Controls.Add($box)
$form.add_KeyDown({ param($s, $e) Add-Content -Path $keyfile -Value ([int]$e.KeyCode) })
$box.add_TextChanged({ Set-Content -Path $textfile -Value $box.Text -NoNewline -Encoding utf8 })
$form.add_Shown({ $box.Focus() })
[System.Windows.Forms.Application]::Run($form)
