@echo off
rem MKTrainerVI setup: puts mktrainervi.dll in the mods folder of every launcher
rem that is already installed on this PC.
rem
rem It only ever writes:
rem   <launcher root>\mods\mktrainervi.dll   (staged as .new, checked, then moved)
rem and, when darner is found, it turns darner's mods folder on:
rem   <darner home>\darner-settings.txt      (adds DARNER_MODS=1; the file from
rem                                           before the change is kept once as
rem                                           darner-settings.txt.mktrainervi-backup)
rem Every other setting, and all saves, data, caches and logs, are left alone.
rem A launcher that has never run is skipped: no launcher folder is ever created.
rem
rem Usage:
rem   MKTrainer-Setup.cmd                install into every launcher found
rem   MKTrainer-Setup.cmd E:\path\Larp   also install into that folder
rem
rem Exit code: 0 installed/up to date, 1 no DLL, 2 no launcher found, 3 some failed.
setlocal EnableExtensions DisableDelayedExpansion
title MKTrainerVI Setup

set "DLL=%~dp0mktrainervi.dll"
set "SEEN="
set /a NEW=0
set /a CURRENT=0
set /a FAILED=0

echo.
echo   ==============================
echo     MKTrainerVI Setup
echo   ==============================
echo.

if not exist "%DLL%" goto :no_dll

if not "%~1"=="" call :install_arg "%~1"
call :appdata_homes
call :darner_homes
call :vodka_home
call :install_folder "%~dp0." "this folder"
for %%I in ("%~dp0..") do call :install_folder "%%~fI" "this folder's parent"

echo.
if "%LARP_NO_MODS%"=="1" echo   [!] LARP_NO_MODS=1 is set in this shell: larp will not load mods until it is unset.
if %NEW%==0 if %CURRENT%==0 goto :nothing
if %NEW% GTR 0 echo   Installed %NEW% copy/copies. Start the game and press F11 to open MKTrainerVI.
if %NEW% GTR 0 echo   Spawn, Find Song, and Locations already include the shipped catalogs.
if %NEW% GTR 0 if %CURRENT% GTR 0 echo   %CURRENT% more folder(s) already had this file.
if %NEW%==0 echo   Already up to date (%CURRENT% folder(s)).
if %FAILED% GTR 0 echo   [!] %FAILED% target(s) failed - see above.
if %FAILED% GTR 0 goto :end_failed
goto :end_ok

:nothing
if %FAILED% GTR 0 goto :nothing_failed
echo   [!] No launcher was found: nothing was installed.
echo       Start your launcher (Larp, Darner, VIctory or Vodka) once, close it, then run this again.
echo       Or name its folder: MKTrainer-Setup.cmd "E:\path\Larp"
goto :end_nothing
:nothing_failed
echo   [!] Nothing was installed: %FAILED% target(s) failed - see above.
goto :end_failed

:no_dll
echo   [!] mktrainervi.dll was not found next to this script.
echo       Put mktrainervi.dll in the same folder as MKTrainer-Setup.cmd and run it again.
goto :end_fail

:end_ok
set "CODE=0"
goto :end
:end_nothing
set "CODE=2"
goto :end
:end_fail
set "CODE=1"
goto :end
:end_failed
set "CODE=3"
:end
echo.
if "%~1"=="" pause
exit /b %CODE%

rem ---------------------------------------------------------------- install

:install_arg
rem %~1 folder named by the user: say why it was skipped when it is not a launcher.
call :resolve "%~1"
if errorlevel 1 goto :ia_bad
call :install_root "%ROOT%" "command line" "%M%"
if errorlevel 1 exit /b 1
if "%DAR%"=="1" call :darner_switch "%ROOT%"
exit /b
:ia_bad
echo   [--] "%~1": no launcher folder (no larp.exe, vodka.exe, darner.exe, victory.exe, bin\larp.exe or mods): skipped.
exit /b

:install_home
rem %~1 launcher home that exists (larp's, a VIctory home): its mods folder is
rem made if the launcher has not made it yet.
call :install_root "%~1" "%~2" "0"
exit /b

:install_folder
rem %~1 folder found by looking around, %~2 label: skipped silently when it is
rem not a launcher folder.
call :resolve "%~1"
if errorlevel 1 exit /b
call :install_root "%ROOT%" "%~2" "%M%"
if errorlevel 1 exit /b 1
if "%DAR%"=="1" call :darner_switch "%ROOT%"
exit /b

:install_root
rem %~1 launcher root or mods folder, %~2 label, %~3 1 when %~1 is the mods folder
set "ROOT=%~1"
set "LABEL=%~2"
set "M=%~3"
set "MODS=%ROOT%\mods"
if "%M%"=="1" set "MODS=%ROOT%"
set "TARGET=%MODS%\mktrainervi.dll"
if not exist "%MODS%\" mkdir "%MODS%" >nul 2>&1
if not exist "%MODS%\" goto :ir_mods_failed
call :seen "%TARGET%"
if not errorlevel 1 goto :ir_dup
if not exist "%TARGET%" goto :ir_copy
fc /b "%DLL%" "%TARGET%" >nul 2>&1
if not errorlevel 1 goto :ir_current
:ir_copy
copy /y "%DLL%" "%TARGET%.new" >nul 2>&1
if errorlevel 1 goto :ir_failed
fc /b "%DLL%" "%TARGET%.new" >nul 2>&1
if errorlevel 1 goto :ir_bad
move /y "%TARGET%.new" "%TARGET%" >nul 2>&1
if errorlevel 1 goto :ir_failed
echo   [OK] %LABEL%: "%TARGET%"
set /a NEW+=1
goto :ir_done
:ir_current
echo   [==] %LABEL%: already has this file: "%TARGET%"
set /a CURRENT+=1
:ir_done
set "SEEN=%SEEN%;%TARGET%;"
exit /b 0
:ir_dup
echo   [==] %LABEL%: same folder as an earlier line: "%TARGET%"
exit /b 0
:ir_mods_failed
echo   [!] %LABEL%: cannot create "%MODS%"
set /a FAILED+=1
exit /b 1
:ir_bad
del /f /q "%TARGET%.new" >nul 2>&1
echo   [!] %LABEL%: the copy did not match the source: "%TARGET%"
set /a FAILED+=1
exit /b 1
:ir_failed
del /f /q "%TARGET%.new" >nul 2>&1
echo   [!] %LABEL%: could not write "%TARGET%"
echo       Close the game (or check permissions), then run this again.
set /a FAILED+=1
exit /b 1

rem ---------------------------------------------------------------- launchers

:appdata_homes
rem larp's default home, and every VIctory home or fork (revictory, ...). The
rem folder existing is the proof the launcher has run here.
if "%LOCALAPPDATA%"=="" exit /b
if exist "%LOCALAPPDATA%\larp\" call :install_home "%LOCALAPPDATA%\larp" "larp"
for /d %%F in ("%LOCALAPPDATA%\*victory") do call :install_home "%%~fF" "%%~nxF"
if exist "%LOCALAPPDATA%\victory-side\" for /d %%F in ("%LOCALAPPDATA%\victory-side\*") do if exist "%%~fF\victory\" call :install_home "%%~fF\victory" "VIctory fork %%~nxF"
exit /b

:darner_homes
call :darner_find
if not defined DARHOME exit /b
call :install_root "%DARHOME%" "darner" "0"
if errorlevel 1 exit /b 1
call :darner_switch "%DARHOME%"
exit /b

:darner_find
rem darner's home, in darner's own order: DARNER_HOME, the folder picked in its
rem F1 menu (folders.txt), %LOCALAPPDATA%\darner, then LocalLow\darner.
set "DARHOME=%DARNER_HOME%"
call :pick_darner
if defined DARHOME exit /b
if not "%LOCALAPPDATA%"=="" if exist "%LOCALAPPDATA%\darner\folders.txt" for /f "usebackq tokens=1,* delims==" %%A in ("%LOCALAPPDATA%\darner\folders.txt") do if /i "%%A"=="DARNER_HOME" set "DARHOME=%%B"
call :pick_darner
if defined DARHOME exit /b
if not "%LOCALAPPDATA%"=="" set "DARHOME=%LOCALAPPDATA%\darner"
call :pick_darner
if defined DARHOME exit /b
if not "%USERPROFILE%"=="" set "DARHOME=%USERPROFILE%\AppData\LocalLow\darner"
call :pick_darner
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
call :vodka_find
if not defined VODHOME exit /b
call :install_folder "%VODHOME%" "vodka"
exit /b

:vodka_find
rem Vodka keeps no home of its own: its launcher names the folder with vodka.exe
rem (or larp.exe beside vodka-launcher.exe) and mods go in <that folder>\mods.
set "VODHOME="
if "%APPDATA%"=="" exit /b
for /f "delims=" %%P in ('powershell -NoProfile -NonInteractive -Command "$f=Join-Path $env:APPDATA 'app.skuza.vodka\launcher-config.json'; if(Test-Path -LiteralPath $f){try{$p=(Get-Content -Raw -LiteralPath $f | ConvertFrom-Json).paths.larpExe; if($p){$p}}catch{}}" 2^>nul') do set "VODHOME=%%~dpP."
exit /b

:darner_switch
rem %~1 darner home. Older darner (around v2026.12.08) loads mods\ only with
rem DARNER_MODS=1 in darner-settings.txt; recent darner (v2026-12-11+) loads mods
rem by default (DARNER_NO_MODS=1 disables) and ignores the line. The switch is
rem kept for the older builds and is harmless on newer ones. Works the file line
rem by line and keeps everything else in it.
set "MKT_DSET=%~1\darner-settings.txt"
set "MKT_DBK=%~1\darner-settings.txt.mktrainervi-backup"
set "DV="
for /f "delims=" %%R in ('powershell -NoProfile -NonInteractive -ExecutionPolicy Bypass -Command "$ErrorActionPreference='Stop'; $f=$env:MKT_DSET; $tmp=$null; try{ $ex=Test-Path -LiteralPath $f; $t=''; $enc=New-Object System.Text.UTF8Encoding($false,$true); if($ex){ $t=$enc.GetString([IO.File]::ReadAllBytes($f)) }; $bom=''; if($t.StartsWith([string][char]65279,[StringComparison]::Ordinal)){ $bom=[string][char]65279; $t=$t.Substring(1) }; $nl=[regex]::Match($t,'\r?\n').Value; if(!$nl){$nl=[string][char]13+[string][char]10}; $v3=($t -match '(?m)^DARNER_MENU_SETTINGS_VERSION=([3-9]|[1-9][0-9]+)\s*$'); $keys='(?im)^[ \t]*DARNER_(NO_)?MODS[ \t]*=[^\r\n]*(?:\r?\n|$)'; if([regex]::Matches($t,$keys).Count -eq 1 -and $t -match '(?m)^[ \t]*DARNER_MODS[ \t]*=[ \t]*1[ \t]*\r?$'){ if($v3){'on'}else{'on-old'} } else{ $empty=(!$ex -or $t.Trim() -eq ''); $out=[regex]::Replace($t,$keys,''); if($empty){$out='DARNER_MENU_SETTINGS_VERSION=3'+$nl+$out}; if($out -and !$out.EndsWith([string][char]10)){$out+=$nl}; $out=$bom+$out+'DARNER_MODS=1'+$nl; if($ex -and ![IO.File]::Exists($env:MKT_DBK)){[IO.File]::Copy($f,$env:MKT_DBK)}; $tmp=$f+'.'+[guid]::NewGuid().ToString('N')+'.tmp'; [IO.File]::WriteAllText($tmp,$out,$enc); if($ex){[IO.File]::Replace($tmp,$f,[System.Management.Automation.Language.NullString]::Value)}else{[IO.File]::Move($tmp,$f)}; if($empty){'made'}elseif($v3){'set'}else{'set-old'} } }catch{'fail'}finally{if($tmp -and [IO.File]::Exists($tmp)){[IO.File]::Delete($tmp)}}" 2^>nul') do set "DV=%%R"
if "%DV%"=="on" goto :ds_on
if "%DV%"=="on-old" goto :ds_on_old
if "%DV%"=="set" goto :ds_set
if "%DV%"=="set-old" goto :ds_set_old
if "%DV%"=="made" goto :ds_made
echo   [!] darner: could not turn its mods folder on: "%MKT_DSET%"
echo       Add this line to that file by hand, or start darner once, close it, then run this again:
echo         DARNER_MODS=1
set /a FAILED+=1
exit /b
:ds_on
echo   [==] darner: mods folder already on: "%MKT_DSET%"
exit /b
:ds_on_old
echo   [==] darner: mods folder already on: "%MKT_DSET%"
echo       darner's next start may migrate that file and drop the line: run this setup again after it.
exit /b
:ds_set
echo   [OK] darner: mods folder turned on: DARNER_MODS=1 in "%MKT_DSET%"
echo       The file from before the change is saved as "%MKT_DBK%".
exit /b
:ds_set_old
echo   [OK] darner: mods folder turned on: DARNER_MODS=1 in "%MKT_DSET%"
echo       darner's next start may migrate that file and drop the line: run this setup again after it.
exit /b
:ds_made
echo   [OK] darner: mods folder turned on: made "%MKT_DSET%" with DARNER_MODS=1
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

:seen
rem %~1 target file already handled in this run? 0 = yes, 1 = no
if "%SEEN%"=="" exit /b 1
echo "%SEEN%"| findstr /l /i /c:";%~1;" >nul 2>&1
if errorlevel 1 exit /b 1
exit /b 0
