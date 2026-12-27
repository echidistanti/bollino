# Makes the installer and the portable zip from target\release\bollino.exe.
$ErrorActionPreference = "Stop"
$v = (Select-String -Path Cargo.toml -Pattern '^version = "(.*)"' | Select-Object -First 1).Matches[0].Groups[1].Value
New-Item -ItemType Directory -Force dist | Out-Null
Compress-Archive -Force -Path target\release\bollino.exe, LICENSE, README.md -DestinationPath "dist\Bollino-$v-windows-x64.zip"
$iscc = "${env:ProgramFiles(x86)}\Inno Setup 6\ISCC.exe"
if (-not (Test-Path $iscc)) { choco install innosetup -y --no-progress }
& $iscc "/DAppVersion=$v" packaging\windows\bollino.iss
if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
