# Makes the installer and the portable 7z from target\release\bollino.exe.
$ErrorActionPreference = "Stop"
$v = (Select-String -Path Cargo.toml -Pattern '^version = "(.*)"' | Select-Object -First 1).Matches[0].Groups[1].Value
New-Item -ItemType Directory -Force dist | Out-Null
7z a -mx=9 "dist\Bollino-$v-windows-x64.7z" .\target\release\bollino.exe .\LICENSE .\README.md
if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
$iscc = "${env:ProgramFiles(x86)}\Inno Setup 6\ISCC.exe"
if (-not (Test-Path $iscc)) { choco install innosetup -y --no-progress }
& $iscc "/DAppVersion=$v" packaging\windows\bollino.iss
if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
