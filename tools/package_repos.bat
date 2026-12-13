@echo off
setlocal
pushd "%~dp0"

where link.exe >nul 2>nul
if errorlevel 1 (
    set "VSWHERE=%ProgramFiles(x86)%\Microsoft Visual Studio\Installer\vswhere.exe"
    if exist "%VSWHERE%" (
        for /f "usebackq delims=" %%I in (`"%VSWHERE%" -latest -products * -requires Microsoft.VisualStudio.Component.VC.Tools.x86.x64 -property installationPath`) do set "VSINSTALL=%%I"
    )
    if defined VSINSTALL (
        if exist "%VSINSTALL%\VC\Auxiliary\Build\vcvars64.bat" (
            call "%VSINSTALL%\VC\Auxiliary\Build\vcvars64.bat"
        )
    )
)

python "%~dp0tools\package_repos.py" %*
set "EXIT_CODE=%ERRORLEVEL%"

popd

echo %cmdcmdline% | find /i "%~f0" >nul
if not errorlevel 1 (
    pause
) else if not "%EXIT_CODE%"=="0" (
    pause
)

exit /b %EXIT_CODE%
