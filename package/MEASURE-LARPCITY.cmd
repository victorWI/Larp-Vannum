@echo off
rem Starts the LarpCity on this PC once with its own timing on, to compare with Vannum.
rem Nothing in LarpCity is changed: the setting only lasts for this start.
setlocal
set "LARP=%LOCALAPPDATA%\CNF-Larp-Community"
if not exist "%LARP%\series-s.cmd" if exist "%LARP%\Larp\series-s.cmd" set "LARP=%LARP%\Larp"
if not exist "%LARP%\series-s.cmd" (
  echo LarpCity's series-s.cmd was not found in:
  echo   %LARP%
  echo Drag the LarpCity folder onto this window and press Enter, or close it.
  set /p "LARP=Folder: "
)
set "LARP=%LARP:"=%"
if not exist "%LARP%\series-s.cmd" (
  echo No series-s.cmd in that folder either. Tell me how you start LarpCity.
  pause
  exit /b 1
)
> "%~dp0larpcity-folder.txt" echo %LARP%
set "LARP_CARD_TIMES=1"
echo LarpCity starts with timing on. Play the same places as in Vannum, then close it
echo and run COLLECT-LOGS.cmd here: its log goes along.
cd /d "%LARP%"
call series-s.cmd
pause
