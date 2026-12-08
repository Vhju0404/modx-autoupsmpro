@echo off
setlocal
cd /d "%~dp0"
set "PATH=%USERPROFILE%\sdk\go1.20.14\bin;C:\Tools\mingw64\bin;%USERPROFILE%\.cargo\bin;%PATH%"

echo [1/3] Build .NET 10 Win32 Client (game\NroClient250.exe)...
pushd client
dotnet publish src\NroClientBase.csproj -c Release -r win-x64 --self-contained true ^
  -p:PublishAot=false -p:PublishSingleFile=true -p:PublishTrimmed=true ^
  -p:IncludeNativeLibrariesForSelfExtract=true -p:EnableCompressionInSingleFile=true ^
  -p:DebugType=none -p:DebugSymbols=false "-p:PathMap=%CD%=/src" -o dist -v minimal
if errorlevel 1 (popd & exit /b 1)
copy /y dist\NroClient250.exe ..\game\NroClient250.exe >nul
popd

echo [2/3] Build Rust IOCP Multi-Session Engine (game\nro-swarm.exe - Win2012+ msvcrt)...
pushd swarm-rs
set "RUSTFLAGS=-C link-self-contained=yes --remap-path-prefix=%USERPROFILE%=/u --remap-path-prefix=%CD%=/src"
cargo +1.77.2 build --release
if errorlevel 1 (popd & exit /b 1)
copy /y target\release\nro-swarm.exe ..\game\nro-swarm.exe >nul
popd

echo [3/3] Build Go QLTK (ModX_HTeam_AutoUpSMPro.exe)...
go build -trimpath -ldflags="-H windowsgui -s -w" -o ModX_HTeam_AutoUpSMPro.exe .
if errorlevel 1 exit /b 1

echo BUILD ALL OK!
