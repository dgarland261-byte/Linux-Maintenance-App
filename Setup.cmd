@echo off
setlocal
cd /d "%~dp0"
echo Creating a private Python environment and installing the listed dependencies.
python -m venv .venv || goto failed
.venv\Scripts\python.exe -m pip install -r requirements.txt || goto failed
echo Setup complete. Open Maintenance.cmd to launch.
if not defined CI pause
exit /b 0
:failed
echo Setup failed. Install 64-bit Python 3.12 with PATH enabled and try again.
if not defined CI pause
exit /b 1
