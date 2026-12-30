@echo off
rem Starts the bot and the dashboard, and opens the dashboard. Closing this window stops the bot.
setlocal
cd /d "%~dp0"
title TrustMeBro
if not exist TrustMeBro.exe (
  echo.
  echo   TrustMeBro.exe is missing. Run setup.bat first.
  echo.
  if not defined TMB_QUIET pause
  exit /b 1
)
.\TrustMeBro.exe check
if errorlevel 1 echo   Trying to start anyway.
.\TrustMeBro.exe --open
if errorlevel 1 (
  echo.
  echo   TrustMeBro ended with an error. The reason is above, the full log is in data\logs
  echo.
  if not defined TMB_QUIET pause
  exit /b 1
)
