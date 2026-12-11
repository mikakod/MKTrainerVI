@echo off
rem MKTrainerVI setup: copies mktrainervi.dll into detected launcher mods folders
rem (Darner, Larp, and VIctory), creating the mods directory if needed.
setlocal
set "DLL=%~dp0mktrainervi.dll"
setlocal enabledelayedexpansion
title MKTrainerVI Setup
echo.
echo   ==============================
echo     MKTrainerVI Setup
echo   ==============================
echo.
if not exist "%DLL%" (
  echo   mktrainervi.dll was not found next to MKTrainer-Setup.cmd.
  echo   Place mktrainervi.dll in the same folder as MKTrainer-Setup.cmd and run it again.
  echo.
  pause
  exit /b 1
)
set "COUNT=0"
for %%L in (darner larp victory) do (
  if exist "%LOCALAPPDATA%\%%L\" (
    if not exist "%LOCALAPPDATA%\%%L\mods\" mkdir "%LOCALAPPDATA%\%%L\mods"
    copy /y "%DLL%" "%LOCALAPPDATA%\%%L\mods\mktrainervi.dll" >nul
    if errorlevel 1 (
      echo   [!] Could not copy into %LOCALAPPDATA%\%%L\mods
      echo       Close the game first, then run MKTrainer-Setup.cmd again.
    ) else (
      echo   [OK] Installed for %%L:  %LOCALAPPDATA%\%%L\mods\mktrainervi.dll
      set /a COUNT+=1
    )
  )
)
if defined DARNER_HOME (
  if exist "%DARNER_HOME%\" (
    if not exist "%DARNER_HOME%\mods\" mkdir "%DARNER_HOME%\mods"
    copy /y "%DLL%" "%DARNER_HOME%\mods\mktrainervi.dll" >nul
    if errorlevel 1 (
      echo   [!] Could not copy into %DARNER_HOME%\mods
      echo       Close the game first, then run MKTrainer-Setup.cmd again.
    ) else (
      echo   [OK] Installed for DARNER_HOME:  %DARNER_HOME%\mods\mktrainervi.dll
      set /a COUNT+=1
    )
  )
)
echo.
if "!COUNT!"=="0" (
  echo   No launcher folder was found in %LOCALAPPDATA%.
  echo   Run Darner, Larp, or VIctory once, or copy mktrainervi.dll manually into your
  echo   launcher's mods folder ^(e.g. ^<Larp^>\mods\ for portable Larp installs^).
) else (
  echo   Done. Start the game and press F11 to open MKTrainerVI.
  echo   Spawn, Find Song, and Locations already include the shipped catalogs.
)
echo.
pause
