@echo off
rem Builds TrustMeBro on this computer and checks everything it needs. Safe to run again at any time.
setlocal EnableExtensions DisableDelayedExpansion
cd /d "%~dp0"
title TrustMeBro setup
set "PATH=%PATH%;%USERPROFILE%\.cargo\bin;%ProgramFiles%\nodejs"
echo.
echo   TrustMeBro setup
echo.
rem A folder with only the finished program needs no building.
if not exist "crates\app\Cargo.toml" goto configure

echo [1/5] Rust and Node.js
where cargo.exe >nul 2>nul
if errorlevel 1 (
  set "WHY=Rust is missing. Install it from https://rustup.rs with the suggested settings, open a new window and run setup.bat again."
  goto fail
)
where node.exe >nul 2>nul
if errorlevel 1 (
  set "WHY=Node.js is missing. Install the LTS version from https://nodejs.org, open a new window and run setup.bat again."
  goto fail
)
set "NODE_MAJOR=0"
for /f "tokens=1 delims=v." %%v in ('node.exe --version') do set "NODE_MAJOR=%%v"
if %NODE_MAJOR% LSS 22 (
  set "WHY=This Node.js is too old. Version 22 or newer is needed, from https://nodejs.org."
  goto fail
)
echo       both are here. Python is not needed.

echo [2/5] Dashboard
pushd web
call npm.cmd ci --no-fund --no-audit
if errorlevel 1 (
  popd
  set "WHY=The dashboard libraries could not be installed. Check your internet connection. The message above has the details."
  goto fail
)
call npm.cmd run build
if errorlevel 1 (
  popd
  set "WHY=The dashboard could not be built. The message above has the details."
  goto fail
)
popd

echo [3/5] Program. The first time takes a few minutes.
cargo.exe build --release --locked -p trustmebro
if errorlevel 1 (
  set "WHY=The program could not be built. If the message above mentions link.exe, install the C++ workload of the Visual Studio Build Tools from https://visualstudio.microsoft.com/visual-cpp-build-tools"
  goto fail
)
if exist TrustMeBro.exe (
  .\TrustMeBro.exe stop
  copy /y TrustMeBro.exe TrustMeBro.old.exe >nul
)
copy /y "target\release\TrustMeBro.exe" TrustMeBro.exe >nul
if errorlevel 1 (
  set "WHY=TrustMeBro.exe could not be replaced. Close the program and run setup.bat again."
  goto fail
)

:configure
if not exist TrustMeBro.exe (
  set "WHY=TrustMeBro.exe is missing from this folder."
  goto fail
)
echo [4/5] FFmpeg and yt-dlp
.\TrustMeBro.exe tools
if errorlevel 1 echo       The bot also runs without them, but then it cannot process videos or import links. Run setup.bat again to retry.

echo [5/5] Configuration and databases
if not exist .env if exist .env.example copy .env.example .env >nul
.\TrustMeBro.exe stop >nul
.\TrustMeBro.exe migrate
if errorlevel 1 goto back
echo.
.\TrustMeBro.exe check
if errorlevel 1 (
  echo.
  echo   Setup is done, but the lines marked FAIL need your attention.
) else (
  echo.
  echo   Setup is done. Start the bot with start.bat
)
echo   Lines marked note are optional. Tokens and keys are entered in the dashboard, or in the file .env
echo.
if not defined TMB_QUIET pause
exit /b 0

:back
if exist TrustMeBro.old.exe copy /y TrustMeBro.old.exe TrustMeBro.exe >nul
set "WHY=The databases could not be brought up to date, so the program from before is back in place. TrustMeBro.exe backups lists your backups."

:fail
echo.
echo   Setup stopped.
echo   %WHY%
echo.
if not defined TMB_QUIET pause
exit /b 1
