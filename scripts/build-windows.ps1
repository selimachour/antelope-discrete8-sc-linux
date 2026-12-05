$ErrorActionPreference = 'Stop'
Set-Location (Join-Path $PSScriptRoot '..')
cargo build --locked --release -p d8-gui -p d8-cli
if ($LASTEXITCODE -ne 0) { throw 'Windows build failed' }
Write-Host 'Built target\release\d8control.exe and d8ctl.exe'
Write-Host 'Start the vendor console, then run: target\release\d8control.exe --observe'
