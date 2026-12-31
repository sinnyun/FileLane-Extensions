@echo off
setlocal
cd /d "%~dp0"
if "%~1"=="" (
    python scripts\extensions.py list
    echo.
    echo Usage: build.bat build svg-renderer --offline --catalog
    echo        build.bat build-all --offline --catalog
    exit /b 0
)
python scripts\extensions.py %*
exit /b %ERRORLEVEL%
