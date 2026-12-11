@echo off
rem MKTrainerVI removal: deletes mktrainervi.dll from detected launcher mods folders.
rem Settings, the log, and vehicles.cache.txt stay in the mktrainervi subfolder.
setlocal enabledelayedexpansion
title MKTrainerVI Remove
echo.
set "FOUND=0"
for %%L in (darner larp victory) do (
  if exist "%LOCALAPPDATA%\%%L\mods\mktrainervi.dll" (
    set "FOUND=1"
    del /f "%LOCALAPPDATA%\%%L\mods\mktrainervi.dll" >nul 2>&1
    if errorlevel 1 (
      echo   [!] Could not remove from %LOCALAPPDATA%\%%L\mods
      echo       Close the game first, then run MKTrainer-Remove.cmd again.
    ) else (
      echo   [OK] Removed from %%L
    )
  )
)
if defined DARNER_HOME (
  if exist "%DARNER_HOME%\mods\mktrainervi.dll" (
    set "FOUND=1"
    del /f "%DARNER_HOME%\mods\mktrainervi.dll" >nul 2>&1
    if errorlevel 1 (
      echo   [!] Could not remove from %DARNER_HOME%\mods
      echo       Close the game first, then run MKTrainer-Remove.cmd again.
    ) else (
      echo   [OK] Removed from DARNER_HOME
    )
  )
)
if "!FOUND!"=="0" (
  echo   MKTrainerVI was not found in %LOCALAPPDATA% or %%DARNER_HOME%%.
  echo   If you use portable Larp, delete ^<Larp^>\mods\mktrainervi.dll manually.
)
echo.
pause
