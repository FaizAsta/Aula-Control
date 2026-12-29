@echo off
cd /d "%~dp0"
title Build Aula Control
where node >nul 2>nul
if errorlevel 1 (
  echo Node.js is not installed. Get it from https://nodejs.org and run this again.
  pause
  exit /b 1
)
if not exist node_modules (
  echo Installing dependencies, this takes a few minutes the first time...
  call npm install
  if errorlevel 1 (
    echo Install failed.
    pause
    exit /b 1
  )
)
echo.
echo Building the Windows installer. This takes a few minutes...
call npm run dist
if errorlevel 1 goto failed
call :rust
echo.
echo Done. The installer is in the dist folder: Aula-Control-Setup.exe
if exist "%~dp0dist\Aula-Control-Rust-Portable.exe" echo The Rust app is there too: Aula-Control-Rust-Portable.exe
echo Double-click it to install Aula Control like any other Windows app.
start "" "%~dp0dist"
pause
exit /b 0

:failed
rem The first build on Windows often needs administrator rights (it unpacks files that contain symbolic links).
rem If we are not an administrator yet, ask Windows for permission and run this same file again.
net session >nul 2>&1
if not errorlevel 1 goto failed_admin
echo.
echo The build failed. Trying again with administrator rights.
echo Click Yes on the Windows prompt that appears.
powershell -NoProfile -Command "Start-Process -FilePath '%~f0' -Verb RunAs"
exit /b 1

:failed_admin
echo.
echo The build failed even with administrator rights. Scroll up to read the error message.
pause
exit /b 1

:rust
rem Also build the Rust app from the rust folder. If this fails, the normal app above is still fine.
if not exist "%~dp0rust\Cargo.toml" exit /b 0
where cargo >nul 2>nul
if errorlevel 1 (
  echo.
  echo Rust is not installed, so the Rust app was skipped. Get it from https://rustup.rs to build it too.
  exit /b 0
)
echo.
echo Building the Rust app. The first time takes several minutes...
set AULA_VERSION=local
pushd "%~dp0rust"
cargo build --release
if errorlevel 1 (
  popd
  echo.
  echo The Rust app failed to build. The normal app is fine. Scroll up to read the error.
  exit /b 0
)
popd
copy /y "%~dp0rust\target\release\aula-control-rust.exe" "%~dp0dist\Aula-Control-Rust-Portable.exe" >nul
exit /b 0
