@echo off
rem tools\check.cmd [args]: tools/check.sh from cmd or PowerShell, where a plain `bash` may be WSL's, not Git Bash
setlocal
set "B=%ProgramFiles%\Git\bin\bash.exe"
if not exist "%B%" for /f "delims=" %%g in ('where git 2^>nul') do (
  if exist "%%~dpg..\bin\bash.exe" set "B=%%~dpg..\bin\bash.exe"
  if exist "%%~dpg..\..\bin\bash.exe" set "B=%%~dpg..\..\bin\bash.exe"
)
if not exist "%B%" (echo Git Bash not found & exit /b 1)
"%B%" "%~dp0check.sh" %*
exit /b %errorlevel%
