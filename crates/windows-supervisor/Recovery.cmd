@echo off
setlocal EnableExtensions DisableDelayedExpansion
set "watch=%~dp0mother-supervisor.exe"
set "find=%SystemRoot%\System32\findstr.exe"
if /I "%~1"=="status" goto status
:menu
echo.
echo M.O.T.H.E.R recovery
echo --------------------
call :status
echo.
echo [C] Check again
echo [P] Pause automatic recovery for maintenance
echo [R] Resume automatic recovery
echo [Q] Quit this menu
echo.
"%SystemRoot%\System32\choice.exe" /C CPRQ /N /M "Choose C, P, R or Q "
if errorlevel 4 exit /b 0
if errorlevel 3 goto resume
if errorlevel 2 goto hold
if errorlevel 1 goto menu
exit /b 0

:hold
"%watch%" pause >nul
if errorlevel 1 (
  echo Pause could not be confirmed. Check the guide before stopping any service.
) else (
  echo Recovery paused. Running services were left alone.
)
goto menu

:resume
"%watch%" resume >nul
if errorlevel 1 (
  echo The supervisor could not start. See RECOVERY.md in this folder.
) else (
  echo Recovery enabled. Service startup may take a few seconds.
)
goto menu

:status
if not exist "%watch%" (
  echo The supervisor executable is missing. See RECOVERY.md.
  exit /b 1
)
"%watch%" status | "%find%" /r /c:"paused.:true" >nul
if not errorlevel 1 (
  echo Automatic recovery is paused until you resume it.
) else (
  "%watch%" status | "%find%" /r /c:"running.:true" >nul
  if errorlevel 1 (
    echo Automatic recovery is stopped.
  ) else (
    echo Automatic recovery is on.
  )
)
"%watch%" preflight 2>nul | "%find%" /r /c:"ready.*ready" >nul
if errorlevel 1 (
  echo Local checks are incomplete. Check again shortly or see RECOVERY.md.
  exit /b 1
)
echo The owner authenticated and the tunnel reports ready.
exit /b 0
