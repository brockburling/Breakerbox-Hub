@echo off
rem Builds the release into dist\<0.x>\ (dist\0.1 for 0.1.x): one file,
rem   Breakerbox Hub Setup <version>.exe  the installer, with the program inside it
rem (and Breakerbox Camera's library inside the program).
cd /d "%~dp0"
for /f "tokens=2 delims== " %%v in ('findstr /b /c:"version = " Cargo.toml') do set BBVER=%%~v
for /f "tokens=1,2 delims=." %%a in ("%BBVER%") do set BBMINOR=%%a.%%b
rem A build folder of its own, so other builds and the development
rem version can build at the same time.
rem In target\shared, whatever the version, so the libraries aren't
rem compiled again at every new 0.x.
set CARGO_TARGET_DIR=%~dp0target\shared\package
rem When the version has changed, the builds of Breakerbox's own parts from
rem the version before are cleared out; the libraries' builds stay.
if not exist "%CARGO_TARGET_DIR%" mkdir "%CARGO_TARGET_DIR%"
set BBSEEN=
if exist "%CARGO_TARGET_DIR%\breakerbox-version.txt" set /p BBSEEN=<"%CARGO_TARGET_DIR%\breakerbox-version.txt"
if not "%BBSEEN%"=="%BBVER%" (
    if not "%BBSEEN%"=="" cargo clean -p breakerbox-app -p breakerbox-core -p breakerbox-devices -p breakerbox-sensors -p breakerbox-look -p breakerbox-install -p breakerbox-setup -p breakerbox-link -p breakerbox-hid -p breakerbox-cooling -p breakerbox-usbsound -p breakerbox-vst3 -p breakerbox-amd -p breakerbox-board -p breakerbox-gear -p breakerbox-audio -p breakerbox-camera -p breakerbox-vcam -p breakerbox-nvidia -p breakerbox-memory -p breakerbox-node -p breakerbox-keyboard -p breakerbox-mouse >nul 2>nul
    >"%CARGO_TARGET_DIR%\breakerbox-version.txt" echo %BBVER%
)
set BBREL=%CARGO_TARGET_DIR%\release
set BBOUT=%~dp0dist\%BBMINOR%

rem First Breakerbox Camera's library, which goes inside the program.
set BREAKERBOX_SETUP_APP=
set BREAKERBOX_SETUP_UNINSTALL=
set BREAKERBOX_CAMERA_DLL=
cargo build --release -p breakerbox-vcam
if errorlevel 1 (
    pause
    exit /b 1
)
rem Then the program, with that library inside it, and its uninstaller.
set BREAKERBOX_CAMERA_DLL=%BBREL%\breakerbox_vcam.dll
cargo build --release -p breakerbox-app -p breakerbox-install
if errorlevel 1 (
    pause
    exit /b 1
)
rem Then Setup, which is built with those two inside it.
set BREAKERBOX_SETUP_APP=%BBREL%\Breakerbox-Hub.exe
set BREAKERBOX_SETUP_UNINSTALL=%BBREL%\Breakerbox-Uninstall.exe
rem PawnIO's own installer goes inside Setup too, when it is there.
set BREAKERBOX_SETUP_PAWNIO=
if exist "%~dp0third_party\pawnio\PawnIO_setup.exe" set BREAKERBOX_SETUP_PAWNIO=%~dp0third_party\pawnio\PawnIO_setup.exe
rem So does usbip-win2's (third_party\usbip\ABOUT.txt says where it is from).
set BREAKERBOX_SETUP_USBIP=
if exist "%~dp0third_party\usbip\USBip-0.9.8.1-x64.exe" set BREAKERBOX_SETUP_USBIP=%~dp0third_party\usbip\USBip-0.9.8.1-x64.exe
cargo build --release -p breakerbox-setup
if errorlevel 1 (
    pause
    exit /b 1
)

if not exist "%BBOUT%" mkdir "%BBOUT%"
rem Only the newest Setup is kept, and nothing else is put here.
del /q "%BBOUT%\Breakerbox Hub Setup *.exe" 2>nul
copy /y "%BBREL%\Breakerbox-Setup.exe" "%BBOUT%\Breakerbox Hub Setup %BBVER%.exe" >nul
if errorlevel 1 (
    echo Setup could not be put in %BBOUT%
    pause
    exit /b 1
)
echo.
echo Breakerbox Hub %BBVER% is ready in %BBOUT%
if "%BREAKERBOX_SETUP_USBIP%"=="" echo   Without usbip-win2: its installer is not in third_party\usbip (see ABOUT.txt there)
echo   Breakerbox Hub Setup %BBVER%.exe   installs it
pause
