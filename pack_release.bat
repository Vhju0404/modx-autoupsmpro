@echo off
setlocal
cd /d "%~dp0"

set "STAGE=release\ModX_HTeam_AutoUpSMPro_v263_Win2012_PureRust"
set "ZIP=release\ModX_HTeam_AutoUpSMPro_v263_Win2012_PureRust.zip"

if exist "%STAGE%" rmdir /s /q "%STAGE%"
if exist "%ZIP%" del /f /q "%ZIP%"
mkdir "%STAGE%\game" >nul 2>&1
mkdir "%STAGE%\build" >nul 2>&1

copy /y ModX_HTeam_AutoUpSMPro.exe "%STAGE%\" >nul
copy /y update.exe "%STAGE%\" >nul
if exist HDSD.txt copy /y HDSD.txt "%STAGE%\" >nul
if exist HDSD.md copy /y HDSD.md "%STAGE%\" >nul
if exist README.md copy /y README.md "%STAGE%\" >nul
if exist build\appicon.ico copy /y build\appicon.ico "%STAGE%\build\" >nul
copy /y game\nro-client.exe "%STAGE%\game\" >nul
copy /y game\nro-swarm.exe "%STAGE%\game\" >nul
robocopy game\assets "%STAGE%\game\assets" /E /NFL /NDL /NJH /NJS /NC /NS >nul

if exist "%STAGE%\data" rmdir /s /q "%STAGE%\data"
if exist "%STAGE%\game\rms_cache" rmdir /s /q "%STAGE%\game\rms_cache"
for /r "%STAGE%" %%f in (*.log *.pdb *.key) do del /f /q "%%f" 2>nul

powershell -NoProfile -Command "Add-Type -AssemblyName System.IO.Compression.FileSystem; [System.IO.Compression.ZipFile]::CreateFromDirectory((Resolve-Path '%STAGE%').Path, (Join-Path (Get-Location).Path '%ZIP%'), [System.IO.Compression.CompressionLevel]::Optimal, $false)"
if errorlevel 1 exit /b 1

echo PACKED: %ZIP%
