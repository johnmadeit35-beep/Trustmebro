@echo off
rem Backs everything up, gets the new version and builds it. If something fails, the program from before stays in place.
rem   update.bat          the program and yt-dlp
rem   update.bat deps     also refreshes the libraries, and keeps the old ones if the tests fail
setlocal EnableExtensions DisableDelayedExpansion
cd /d "%~dp0"
title TrustMeBro update
set "PATH=%PATH%;%USERPROFILE%\.cargo\bin;%ProgramFiles%\nodejs"
echo.
if not exist TrustMeBro.exe goto fetch
echo   Backup first
.\TrustMeBro.exe backup
if errorlevel 1 (
  set "WHY=The backup failed, so nothing was changed."
  goto fail
)

:fetch
if not exist .git (
  echo   This folder is not connected to a repository. To get a new version, copy its files over this folder before you run update.bat.
  goto helpers
)
echo   Getting the new version
git.exe pull --ff-only
if errorlevel 1 (
  set "WHY=The new version could not be fetched. Nothing was changed."
  goto fail
)

:helpers
if exist tools\yt-dlp.exe (
  echo   Updating yt-dlp
  tools\yt-dlp.exe -U
)
if /i not "%~1"=="deps" goto build
echo   Refreshing the libraries
copy /y Cargo.lock "%TEMP%\tmb-Cargo.lock" >nul
copy /y web\package-lock.json "%TEMP%\tmb-package-lock.json" >nul
cargo.exe update
if errorlevel 1 goto undo
call npm.cmd --prefix web update --no-fund --no-audit
if errorlevel 1 goto undo
call npm.cmd --prefix web run build
if errorlevel 1 goto undo
call npm.cmd --prefix web test
if errorlevel 1 goto undo
cargo.exe test --workspace
if errorlevel 1 goto undo

:build
call "%~dp0setup.bat"
exit /b %errorlevel%

:undo
copy /y "%TEMP%\tmb-Cargo.lock" Cargo.lock >nul
copy /y "%TEMP%\tmb-package-lock.json" web\package-lock.json >nul
set "WHY=The new libraries did not pass the tests, so the old versions are back. The running program was not touched."

:fail
echo.
echo   Update stopped.
echo   %WHY%
echo.
if not defined TMB_QUIET pause
exit /b 1
