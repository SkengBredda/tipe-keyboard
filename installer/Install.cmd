@echo off
powershell -NoProfile -ExecutionPolicy Bypass -File "%~dp0install.ps1"
rem After an update from the tray, close by itself unless something went wrong.
if /i "%~1"=="/update" (
  if errorlevel 1 pause
  exit /b
)
pause
