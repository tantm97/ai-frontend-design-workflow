@echo off
rem dfw launcher for Windows (the sh launcher bin\dfw does the same elsewhere).
rem Runs the native dfw binary installed for this plugin version: <dfw home>\bin\<version>\dfw.exe,
rem where <dfw home> is DFW_HOME, else %XDG_CONFIG_HOME%\dfw, else %USERPROFILE%\.config\dfw.
rem DFW_BIN=<executable> runs that binary instead (tests and development).
rem Delayed expansion stays off: with it on, cmd.exe drops every "!" from the arguments in %*.
rem So no value is read inside a ( ) block after it changed there: the runs are labels below.
setlocal EnableExtensions DisableDelayedExpansion
set "ROOT=%~dp0.."
for %%I in ("%ROOT%") do set "ROOT=%%~fI"
set "DFW_PLUGIN_ROOT=%ROOT%"
if defined DFW_BIN if exist "%DFW_BIN%" goto run_dfw_bin
set "MANIFEST=%ROOT%\.claude-plugin\plugin.json"
if not exist "%MANIFEST%" set "MANIFEST=%ROOT%\plugin.json"
set "VER="
if exist "%MANIFEST%" (
  for /f "tokens=2 delims=:," %%V in ('findstr /r /c:"\"version\"" "%MANIFEST%"') do if not defined VER set "VER=%%~V"
)
if defined VER set "VER=%VER: =%"
if defined VER set "VER=%VER:"=%"
if defined DFW_HOME (set "HOME_DIR=%DFW_HOME%") else if defined XDG_CONFIG_HOME (set "HOME_DIR=%XDG_CONFIG_HOME%\dfw") else (set "HOME_DIR=%USERPROFILE%\.config\dfw")
if defined VER if exist "%HOME_DIR%\bin\%VER%\dfw.exe" goto run_exact
rem The binary of this plugin version is missing. Its download, and what the two hooks say about it,
rem are in the sh launcher: it runs in the sh of Git for Windows, from which the plugin came.
if /i "%~1 %~2"=="setup --binary" goto by_sh
if /i "%~1 %~2"=="hook pre-tool-use" goto by_sh
if /i "%~1 %~2"=="hook session-start" goto by_sh
:without_sh
rem The newest installed one (folders sorted by version).
set "NEWEST="
if exist "%HOME_DIR%\bin" (
  for /f "delims=" %%D in ('dir /b /ad "%HOME_DIR%\bin" 2^>nul') do (
    if exist "%HOME_DIR%\bin\%%D\dfw.exe" call :newer "%%D"
  )
)
if /i "%~1 %~2"=="setup --binary" goto by_hand
if defined NEWEST goto run_newest
rem Nothing installed. A hook must not block the session (hooks fail open): one line, exit 0.
if /i "%~1"=="hook" goto hook_without_binary
echo dfw: the dfw binary is not installed ^(looked in %HOME_DIR%\bin\%VER%\^).>&2
echo   After the user's yes, this downloads it ^(8 to 10 MB^) from https://github.com/tantm97/ai-frontend-design-workflow/releases/tag/v%VER%, checks it against SHA256SUMS and changes nothing else ^(PowerShell^):>&2
echo   ^& "%ROOT%\bin\dfw.cmd" setup --binary>&2
exit /b 127

:hook_without_binary
echo dfw: hook skipped, the dfw binary is not installed. Install it ^(PowerShell^): ^& "%ROOT%\bin\dfw.cmd" setup --binary>&2
exit /b 0

:by_hand
echo dfw: no sh of Git for Windows was found, so nothing was downloaded. By hand: download dfw-%VER%-win32-x64.exe from https://github.com/tantm97/ai-frontend-design-workflow/releases/tag/v%VER%, check it against SHA256SUMS there, save it as %HOME_DIR%\bin\%VER%\dfw.exe>&2
echo   ^(or, with Node.js: npx github:tantm97/ai-frontend-design-workflow^)>&2
exit /b 127

rem The sh launcher with the same arguments. Git says where it is; NoDefaultCurrentDirectoryInExePath
rem keeps cmd.exe from starting a "git" that lies in the current folder.
:by_sh
set "SH="
set "NoDefaultCurrentDirectoryInExePath=1"
for /f "delims=" %%G in ('git --exec-path 2^>nul') do for %%R in ("%%~G\..\..\..") do if exist "%%~fR\usr\bin\sh.exe" set "SH=%%~fR"
set "NoDefaultCurrentDirectoryInExePath="
if not defined SH goto without_sh
rem Git's tools first (Windows has another sort and find), its curl last.
set "PATH=%SH%\usr\bin;%PATH%;%SH%\mingw64\bin"
set "DFW_HOME=%HOME_DIR:\=/%"
set "LAUNCHER=%ROOT:\=/%/bin/dfw"
set DFW_SETUP_LINE=^& "%ROOT%\bin\dfw.cmd" setup --binary
"%SH%\usr\bin\sh.exe" "%LAUNCHER%" %*
exit /b %ERRORLEVEL%

:run_dfw_bin
"%DFW_BIN%" %*
exit /b %ERRORLEVEL%

:run_exact
"%HOME_DIR%\bin\%VER%\dfw.exe" %*
exit /b %ERRORLEVEL%

:run_newest
echo dfw: no binary for plugin version %VER%; running %NEWEST%. After the user's yes, this downloads it ^(PowerShell^): ^& "%ROOT%\bin\dfw.cmd" setup --binary>&2
"%HOME_DIR%\bin\%NEWEST%\dfw.exe" %*
exit /b %ERRORLEVEL%

rem :newer "<version>": keep the higher of NEWEST and the given version (major.minor.patch).
:newer
set "CAND=%~1"
if not defined NEWEST (set "NEWEST=%CAND%" & exit /b 0)
for /f "tokens=1-3 delims=." %%a in ("%CAND%") do (set /a "C1=%%a+0, C2=%%b+0, C3=%%c+0" 2>nul)
for /f "tokens=1-3 delims=." %%a in ("%NEWEST%") do (set /a "N1=%%a+0, N2=%%b+0, N3=%%c+0" 2>nul)
if %C1% gtr %N1% (set "NEWEST=%CAND%" & exit /b 0)
if %C1% lss %N1% exit /b 0
if %C2% gtr %N2% (set "NEWEST=%CAND%" & exit /b 0)
if %C2% lss %N2% exit /b 0
if %C3% gtr %N3% set "NEWEST=%CAND%"
exit /b 0
