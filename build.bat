@echo off
chcp 65001 >nul
setlocal
cd /d "%~dp0"

set "PATH=%USERPROFILE%\.cargo\bin;C:\Tools\mingw64\bin;%PATH%"
set "RUSTUP_TOOLCHAIN=1.77.2-x86_64-pc-windows-gnu"
set "GO_BIN=%USERPROFILE%\sdk\go1.20.14\bin\go.exe"
if not exist "%GO_BIN%" set "GO_BIN=go"

for %%I in ("%CD%\..\Client-Game nro\nro-client-rs") do set "NRO_CLIENT_RS=%%~fI"
for %%I in ("%CD%\..") do set "WORKSPACE_PARENT=%%~fI"
set "UP_ESC=%USERPROFILE:\=\\%"
set "WP_ESC=%WORKSPACE_PARENT:\=\\%"
set "CD_ESC=%CD:\=\\%"
set "NRO_ESC=%NRO_CLIENT_RS:\=\\%"
set "RF_CFG=build.rustflags=[\"-C\",\"link-self-contained=yes\",\"--remap-path-prefix=%UP_ESC%=/u\",\"--remap-path-prefix=%WP_ESC%=/w\",\"--remap-path-prefix=%CD_ESC%=/src\",\"--remap-path-prefix=%NRO_ESC%=/nro\"]"

echo === [1/5] Rust 1.77.2 Workspace Unit Tests ===
cargo +1.77.2 test --workspace --config "%RF_CFG%"
if errorlevel 1 exit /b 1

echo === [2/5] Build Pure Rust Client + Swarm + Updater (Win Server 2012 R2 - Win 11) ===
cargo +1.77.2 build --release --workspace --config "%RF_CFG%"
if errorlevel 1 exit /b 1

if not exist "game" mkdir "game"
copy /Y "target\release\nro-swarm.exe" "game\nro-swarm.exe" >nul
if errorlevel 1 exit /b 1
copy /Y "target\release\nro-client.exe" "game\nro-client.exe" >nul
if errorlevel 1 exit /b 1
copy /Y "target\release\update.exe" "update.exe" >nul
if errorlevel 1 exit /b 1
if exist "game\NroClient250.exe" del /f /q "game\NroClient250.exe" >nul

echo === [3/5] Build Go 1.20 QLTK (ModX_HTeam_AutoUpSMPro.exe) + Go Tests ===
"%GO_BIN%" version
"%GO_BIN%" test -count=1 ./...
if errorlevel 1 exit /b 1
"%GO_BIN%" build -trimpath -ldflags="-H windowsgui -s -w" -o ModX_HTeam_AutoUpSMPro.exe .
if errorlevel 1 exit /b 1

echo === [4/5] Win Server 2012 R2 PE ABI Audit ===
for %%E in ("ModX_HTeam_AutoUpSMPro.exe" "update.exe" "game\nro-swarm.exe" "game\nro-client.exe") do (
    echo   Checking %%~E ...
    objdump -p %%E | findstr /I /C:"api-ms-win-" /C:"ProcessPrng" /C:"bcryptprimitives" /C:"WaitOnAddress" /C:"GetTempPath2W" /C:"SetThreadDescription" >nul
    if not errorlevel 1 (
        echo   [FAIL] %%~E imports Win10-only symbols!
        objdump -p %%E | findstr /I /C:"api-ms-win-" /C:"ProcessPrng" /C:"bcryptprimitives" /C:"WaitOnAddress" /C:"GetTempPath2W" /C:"SetThreadDescription"
        exit /b 1
    )
    objdump -p %%E | findstr /I /C:"MajorSubsystemVersion	10" /C:"MajorSubsystemVersion 10" >nul
    if not errorlevel 1 (
        echo   [FAIL] %%~E Subsystem=10.0 cannot launch on Win Server 2012!
        exit /b 1
    )
    echo   [OK] %%~E Win2012R2 clean
)

echo === [5/5] Pure Rust Client + Swarm + Updater Offline Self-Test + Win32 DIB Smoke Test ===
"update.exe" --selftest
if errorlevel 1 exit /b 1
"game\nro-swarm.exe" --selftest
if errorlevel 1 exit /b 1
"game\nro-client.exe" --selftest --width 380 --height 240
if errorlevel 1 exit /b 1
"game\nro-client.exe" --smoke-window-ms 400 --width 380 --height 240
if errorlevel 1 exit /b 1

echo BUILD ALL OK (Win Server 2012 R2 - Win 11 Native)!
