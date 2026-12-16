@echo off
setlocal enabledelayedexpansion

set "DRIVER_DIR=%~dp0"
set "WDI=%DRIVER_DIR%wdi-simple.exe"
set "LOG=%TEMP%\atlas-usb-driver-install.log"
set "PNPUTIL=%SystemRoot%\System32\pnputil.exe"
if exist "%SystemRoot%\Sysnative\pnputil.exe" set "PNPUTIL=%SystemRoot%\Sysnative\pnputil.exe"

echo ================================================== > "%LOG%"
echo Atlas Hardware Manager USB Boot Driver Installer >> "%LOG%"
echo Date: %DATE% %TIME% >> "%LOG%"
echo Driver dir: %DRIVER_DIR% >> "%LOG%"
echo pnputil: %PNPUTIL% >> "%LOG%"
echo ================================================== >> "%LOG%"

if not exist "%WDI%" (
  echo ERROR: wdi-simple.exe not found at "%WDI%" >> "%LOG%"
  exit /b 0
)

for %%P in (2712 2711 2764 2763) do (
  set "WORK=%TEMP%\atlas-usb-driver-%%P"
  if exist "!WORK!" rd /s /q "!WORK!" >nul 2>&1
  echo --- Preparing WinUSB driver for 0x0a5c:0x%%P --- >> "%LOG%"
  "%WDI%" -d "!WORK!" -f "atlas_bcm%%P.inf" -n "Prometheus Dynamics USB Boot" -v 0x0a5c -p 0x%%P -t 0 -x >> "%LOG%" 2>&1
  echo wdi_exit=!ERRORLEVEL! >> "%LOG%"
  if exist "!WORK!\atlas_bcm%%P.inf" (
    echo --- Staging atlas_bcm%%P.inf with pnputil --- >> "%LOG%"
    "%PNPUTIL%" /add-driver "!WORK!\atlas_bcm%%P.inf" /install >> "%LOG%" 2>&1
    echo pnputil_exit=!ERRORLEVEL! >> "%LOG%"
  ) else (
    echo ERROR: atlas_bcm%%P.inf was not generated >> "%LOG%"
  )
  if exist "!WORK!" rd /s /q "!WORK!" >nul 2>&1
)

echo Done. >> "%LOG%"
exit /b 0
