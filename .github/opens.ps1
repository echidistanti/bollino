# Installs Bollino from its installer, opens it and fails if it does not stay up. The picture goes in opened\.
$ErrorActionPreference = "Stop"
New-Item -ItemType Directory -Force opened | Out-Null
$setup = (Get-Item dist\*-setup.exe).FullName
Start-Process -Wait $setup "/VERYSILENT", "/SUPPRESSMSGBOXES", "/CURRENTUSER", "/LOG=opened\setup.txt"
$exe = "$env:LOCALAPPDATA\Programs\Bollino\bollino.exe"
$env:BOLLINO_HOME = "$env:TEMP\bollino-home"
$p = Start-Process -PassThru $exe "`"$PWD\tests\data`"" -RedirectStandardError opened\log.txt
Start-Sleep 20
Add-Type -AssemblyName System.Windows.Forms, System.Drawing
$b = [System.Windows.Forms.Screen]::PrimaryScreen.Bounds
$i = New-Object System.Drawing.Bitmap $b.Width, $b.Height
[System.Drawing.Graphics]::FromImage($i).CopyFromScreen($b.Location, [System.Drawing.Point]::Empty, $b.Size)
$i.Save("$PWD\opened\window.png")
$p.Refresh()
if ($p.HasExited) { Get-Content opened\log.txt; throw "Bollino is not running" }
if ($p.MainWindowTitle -eq "") { throw "Bollino has no window" }
$p.MainWindowTitle
Stop-Process $p
