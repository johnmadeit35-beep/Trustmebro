@echo off
rem Lets the bot finish what it is doing and closes it.
cd /d "%~dp0"
if not exist TrustMeBro.exe (
  echo   TrustMeBro.exe is missing. Run setup.bat first.
  exit /b 1
)
.\TrustMeBro.exe stop
if errorlevel 1 if not defined TMB_QUIET pause
