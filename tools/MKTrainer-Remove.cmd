@echo off
rem MKTrainerVI removal: deletes mktrainervi.dll from the mods folder of every
rem launcher found on this PC.
rem
rem Only that file is deleted (and a leftover mktrainervi.dll.new). Settings,
rem logs and caches in mods\mktrainervi\ are kept, no folder is ever removed, and
rem darner's darner-settings.txt is left exactly as it is.
rem
rem Usage:
rem   MKTrainer-Remove.cmd                remove from every launcher found
rem   MKTrainer-Remove.cmd E:\path\Larp   also remove from that folder
rem
rem Exit code: 0 removed, 2 nothing found, 3 some removals failed.
setlocal EnableExtensions DisableDelayedExpansion
title MKTrainerVI Remove

set /a REMOVED=0
set /a FAILED=0

echo.
if not "%~1"=="" call :remove_arg "%~1"
call :appdata_homes
call :darner_homes
call :vodka_home
call :remove_folder "%~dp0." "this folder"
for %%I in ("%~dp0..") do call :remove_folder "%%~fI" "this folder's parent"

echo.
if %REMOVED% GTR 0 echo   Removed %REMOVED% file(s).
if %FAILED% GTR 0 echo   [!] %FAILED% file(s) could not be removed - see above.
if %FAILED% GTR 0 goto :end_failed
if %REMOVED% GTR 0 goto :end_ok
echo   MKTrainerVI was not found: nothing to remove.
echo       If it is in a portable folder, name it: MKTrainer-Remove.cmd "E:\path\Larp"
goto :end_nothing

:end_ok
set "CODE=0"
goto :end
:end_failed
set "CODE=3"
goto :end
:end_nothing
set "CODE=2"
:end
echo.
if "%~1"=="" pause
exit /b %CODE%

rem ---------------------------------------------------------------- remove

:remove_arg
rem %~1 folder named by the user: say why it was skipped when it is not a launcher.
call :resolve "%~1"
if errorlevel 1 goto :ra_bad
call :remove_root "%ROOT%" "command line" "%M%"
exit /b
:ra_bad
echo   [--] "%~1": no launcher folder (no larp.exe, vodka.exe, darner.exe, victory.exe, bin\larp.exe or mods): skipped.
exit /b

:remove_home
rem %~1 launcher home that exists, %~2 label
call :remove_root "%~1" "%~2" "0"
exit /b

:remove_folder
rem %~1 folder found by looking around, %~2 label: skipped silently when it is
rem not a launcher folder.
call :resolve "%~1"
if errorlevel 1 exit /b
call :remove_root "%ROOT%" "%~2" "%M%"
exit /b

:remove_root
rem %~1 launcher root or mods folder, %~2 label, %~3 1 when %~1 is the mods folder
set "ROOT=%~1"
set "LABEL=%~2"
set "M=%~3"
set "MODS=%ROOT%\mods"
if "%M%"=="1" set "MODS=%ROOT%"
call :remove_one "%MODS%\mktrainervi.dll" "%LABEL%"
del /f /q "%MODS%\mktrainervi.dll.new" >nul 2>&1
if "%M%"=="1" exit /b
call :remove_one "%ROOT%\bin\mods\mktrainervi.dll" "%LABEL%"
del /f /q "%ROOT%\bin\mods\mktrainervi.dll.new" >nul 2>&1
exit /b

:remove_one
if not exist "%~1" exit /b
del /f /q "%~1" >nul 2>&1
if exist "%~1" goto :remove_failed
echo   [OK] %~2: removed "%~1"
set /a REMOVED+=1
exit /b

:remove_failed
echo   [!] %~2: could not remove "%~1"
echo       Close the game (or check permissions), then run this again.
set /a FAILED+=1
exit /b

rem ---------------------------------------------------------------- launchers

:appdata_homes
rem larp's default home, and every VIctory home or fork (revictory, ...).
if "%LOCALAPPDATA%"=="" exit /b
if exist "%LOCALAPPDATA%\larp\" call :remove_home "%LOCALAPPDATA%\larp" "larp"
for /d %%F in ("%LOCALAPPDATA%\*victory") do call :remove_home "%%~fF" "%%~nxF"
if exist "%LOCALAPPDATA%\victory-side\" for /d %%F in ("%LOCALAPPDATA%\victory-side\*") do if exist "%%~fF\victory\" call :remove_home "%%~fF\victory" "VIctory fork %%~nxF"
exit /b

:darner_homes
rem darner's home, in darner's own order: DARNER_HOME, the folder picked in its
rem F1 menu (folders.txt), %LOCALAPPDATA%\darner, then LocalLow\darner.
set "DARHOME=%DARNER_HOME%"
call :pick_darner
if defined DARHOME goto :dh_found
if not "%LOCALAPPDATA%"=="" if exist "%LOCALAPPDATA%\darner\folders.txt" for /f "usebackq tokens=1,* delims==" %%A in ("%LOCALAPPDATA%\darner\folders.txt") do if /i "%%A"=="DARNER_HOME" set "DARHOME=%%B"
call :pick_darner
if defined DARHOME goto :dh_found
if not "%LOCALAPPDATA%"=="" set "DARHOME=%LOCALAPPDATA%\darner"
call :pick_darner
if defined DARHOME goto :dh_found
if not "%USERPROFILE%"=="" set "DARHOME=%USERPROFILE%\AppData\LocalLow\darner"
call :pick_darner
if not defined DARHOME exit /b
:dh_found
call :remove_root "%DARHOME%" "darner" "0"
exit /b

:pick_darner
rem keeps DARHOME only when that folder exists; drops quotes, a trailing slash
rem and a bare drive.
if not defined DARHOME exit /b
for %%I in ("%DARHOME%") do set "DARHOME=%%~fI"
if "%DARHOME:~-1%"=="\" set "DARHOME=%DARHOME:~0,-1%"
if "%DARHOME:~1%"==":" set "DARHOME="
if not exist "%DARHOME%\" set "DARHOME="
exit /b

:vodka_home
rem Vodka's launcher names the folder with vodka.exe (or larp.exe beside
rem vodka-launcher.exe), and its mods folder is beside it.
if "%APPDATA%"=="" exit /b
for /f "delims=" %%P in ('powershell -NoProfile -NonInteractive -Command "$f=Join-Path $env:APPDATA 'app.skuza.vodka\launcher-config.json'; if(Test-Path -LiteralPath $f){try{$p=(Get-Content -Raw -LiteralPath $f | ConvertFrom-Json).paths.larpExe; if($p){$p}}catch{}}" 2^>nul') do call :remove_folder "%%~dpP." "vodka"
exit /b

rem ---------------------------------------------------------------- helpers

:resolve
rem %~1 candidate folder. Sets ROOT (the launcher root), M (1 when %~1 already
rem is its mods folder) and DAR (1 when it is darner's home). 0 ok, 1 not a launcher.
set "ROOT="
set "M=0"
set "DAR=0"
set "R=%~1"
if "%R%"=="" exit /b 1
for %%I in ("%R%") do set "R=%%~fI"
if not exist "%R%\" exit /b 1
if "%R:~-1%"=="\" set "R=%R:~0,-1%"
for %%I in ("%R%") do set "RN=%%~nxI"
if /i "%RN%"=="mods" goto :rs_mods
if /i not "%RN%"=="bin" goto :rs_exes
if exist "%R%\larp.exe" goto :rs_bin_up
if exist "%R%\vodka.exe" goto :rs_bin_up
if exist "%R%\darner.exe" goto :rs_bin_up
if exist "%R%\bandaid.exe" goto :rs_bin_up
if exist "%R%\minixs.exe" goto :rs_bin_up
if exist "%R%\larpicity.exe" goto :rs_bin_up
goto :rs_exes
:rs_bin_up
rem the launcher exe sits in bin, so its mods folder is the root, one level up
for %%I in ("%R%\..") do set "R=%%~fI"
:rs_exes
if exist "%R%\larp.exe" goto :rs_ok
if exist "%R%\vodka.exe" goto :rs_ok
if exist "%R%\darner.exe" goto :rs_ok
if exist "%R%\victory.exe" goto :rs_ok
if exist "%R%\foxhound.exe" goto :rs_ok
if exist "%R%\oceandrive.exe" goto :rs_ok
if exist "%R%\bandaid.exe" goto :rs_ok
if exist "%R%\minixs.exe" goto :rs_ok
if exist "%R%\larpicity.exe" goto :rs_ok
if exist "%R%\bin\larp.exe" goto :rs_ok
if exist "%R%\bin\vodka.exe" goto :rs_ok
if exist "%R%\bin\darner.exe" goto :rs_ok
if exist "%R%\.darner-root" goto :rs_darner
if exist "%R%\darner-settings.txt" goto :rs_darner
if exist "%R%\mods\" goto :rs_ok
exit /b 1
:rs_mods
set "M=1"
goto :rs_ok
:rs_darner
set "DAR=1"
:rs_ok
set "ROOT=%R%"
exit /b 0
