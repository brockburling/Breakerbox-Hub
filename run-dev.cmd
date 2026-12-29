@echo off
rem Builds and starts the development version of Breakerbox.
rem This window shows the build and closes by itself once Breakerbox has
rem started; it stays open only if the build fails, so the reason can be
rem read. Closing Breakerbox's window leaves it in the tray; "Quit" in the
rem tray icon's menu stops it.
cd /d "%~dp0"
rem Builds go in target\shared\dev-run whatever the version, so the
rem libraries Breakerbox uses are compiled once and not again at every new
rem 0.x. It is a folder of its own inside target\shared so another build
rem can build and test while this Breakerbox is running.
for /f "tokens=2 delims== " %%v in ('findstr /b /c:"version = " Cargo.toml') do set BBVER=%%~v
for /f "tokens=1,2 delims=." %%a in ("%BBVER%") do set BBMINOR=%%a.%%b
set CARGO_TARGET_DIR=%~dp0target\shared\dev-run
rem A Breakerbox still running from the last start would block the new
rem build: ask it to stop first, and give it a moment.
set BBEXE=%CARGO_TARGET_DIR%\debug\Breakerbox-Hub.exe
rem Up to 0.23 the file was Breakerbox.exe: one still running is asked too.
if exist "%CARGO_TARGET_DIR%\debug\Breakerbox.exe" (
    "%CARGO_TARGET_DIR%\debug\Breakerbox.exe" --quit
    timeout /t 5 /nobreak >nul
)
if exist "%BBEXE%" (
    "%BBEXE%" --quit
    timeout /t 5 /nobreak >nul
)
rem The first time: the folder this version had to itself (target\0.3, say)
rem becomes target\shared, so what is already built is kept. A Breakerbox
rem running from it is asked to stop first, or the folder can't be renamed.
if not exist "%~dp0target\shared" if exist "%~dp0target\%BBMINOR%" (
    if exist "%~dp0target\%BBMINOR%\dev-run\debug\Breakerbox.exe" (
        "%~dp0target\%BBMINOR%\dev-run\debug\Breakerbox.exe" --quit
        timeout /t 5 /nobreak >nul
    )
    ren "%~dp0target\%BBMINOR%" shared
)
rem When the version has changed, the builds of Breakerbox's own parts from
rem the version before are cleared out, so they don't pile up. They are
rem rebuilt for the new version anyway; the libraries' builds stay.
if not exist "%CARGO_TARGET_DIR%" mkdir "%CARGO_TARGET_DIR%"
set BBSEEN=
if exist "%CARGO_TARGET_DIR%\breakerbox-version.txt" set /p BBSEEN=<"%CARGO_TARGET_DIR%\breakerbox-version.txt"
if not "%BBSEEN%"=="%BBVER%" (
    if not "%BBSEEN%"=="" cargo clean -p breakerbox-app -p breakerbox-core -p breakerbox-devices -p breakerbox-sensors -p breakerbox-look -p breakerbox-install -p breakerbox-setup -p breakerbox-link -p breakerbox-hid -p breakerbox-cooling -p breakerbox-usbsound -p breakerbox-vst3 -p breakerbox-amd -p breakerbox-board -p breakerbox-gear -p breakerbox-audio -p breakerbox-camera -p breakerbox-vcam -p breakerbox-nvidia -p breakerbox-memory -p breakerbox-node -p breakerbox-keyboard -p breakerbox-mouse >nul 2>nul
    >"%CARGO_TARGET_DIR%\breakerbox-version.txt" echo %BBVER%
)
rem Breakerbox Camera's library is built beside the program.
cargo build -p breakerbox-app -p breakerbox-vcam
if errorlevel 1 (
    pause
    exit /b 1
)
rem Started on its own, not held by this window.
start "" "%BBEXE%"
