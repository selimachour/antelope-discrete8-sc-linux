@echo off
powershell.exe -NoProfile -ExecutionPolicy Bypass -File "%~dp0diagnose-windows-usb.ps1"
if errorlevel 1 echo Diagnostic report failed; please copy the error above.
pause
