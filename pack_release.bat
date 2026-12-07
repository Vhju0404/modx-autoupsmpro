@echo off
setlocal
cd /d "%~dp0"

set "STAGE=release\ModX_HTeam_AutoUpSMPro_v250_Public"
set "ZIP=release\ModX_HTeam_AutoUpSMPro_v250_Public.zip"

if exist "%STAGE%" rmdir /s /q "%STAGE%"
if exist "%ZIP%" del /f /q "%ZIP%"
mkdir "%STAGE%\game" >nul 2>&1
mkdir "%STAGE%\build" >nul 2>&1

copy /y ModX_HTeam_AutoUpSMPro.exe "%STAGE%\" >nul
copy /y HDSD.md "%STAGE%\" >nul
copy /y README.md "%STAGE%\" >nul
if exist build\appicon.ico copy /y build\appicon.ico "%STAGE%\build\" >nul
copy /y game\NroClient250.exe "%STAGE%\game\" >nul
copy /y game\nro-swarm.exe "%STAGE%\game\" >nul
robocopy game\assets "%STAGE%\game\assets" /E /NFL /NDL /NJH /NJS /NC /NS >nul

powershell -NoProfile -Command "Compress-Archive -Path '%STAGE%\*' -DestinationPath '%ZIP%' -Force"
if errorlevel 1 exit /b 1

echo PACKED: %ZIP%
