@echo off
setlocal
cd /d "%~dp0"
if not exist ".venv\Scripts\python.exe" (
  echo Run Setup.cmd first.
  pause
  exit /b 1
)
.venv\Scripts\python.exe -B app.py %*
if errorlevel 1 (
  echo Check the Windows App Runtime 1.8 x64 installation.
  if not defined CI pause
  exit /b 1
)
