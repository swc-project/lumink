@echo off
setlocal DisableDelayedExpansion
set "folder=%~1"
if not defined folder set "folder=%~dp0scans"
if not exist "%folder%\" goto :missing

set /a pages=0
for %%F in ("%folder%\*.tif") do (
    set /a pages+=1
    rem Save the name first to preserve literal exclamation marks.
    set "page=%%~nxF"
    setlocal EnableDelayedExpansion
    echo !pages! ^| "!page!"
    endlocal
)
echo Total: %pages%
exit /b 0

:missing
echo Cannot open "%folder%" 1>&2
exit /b 2
