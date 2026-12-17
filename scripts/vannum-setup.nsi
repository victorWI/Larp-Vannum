; Larp-Vannum's installer (NSIS 3, per user, no administrator rights).
; scripts\package-vannum.ps1 runs it with:
;   /DVERSION /DPAYLOAD=<Larp-Vannum-x.y.z folder> /DICON /DOUTFILE /DUNINSTALL_FILES
;
; Running a newer one over an older one updates it. Saves, settings and the
; shader cache stay; a changed vannum.ini is kept as vannum-previous.ini.

Unicode True
!include "MUI2.nsh"

!define APP "Vannum"
!define UNKEY "Software\Microsoft\Windows\CurrentVersion\Uninstall\Larp-Vannum"
!define APPKEY "Software\Larp-Vannum"

Name "${APP} ${VERSION}"
OutFile "${OUTFILE}"
InstallDir "$LOCALAPPDATA\Larp-Vannum"
InstallDirRegKey HKCU "${APPKEY}" "InstallDir"
RequestExecutionLevel user
SetCompressor /SOLID lzma
BrandingText "Larp-Vannum ${VERSION}"

!define MUI_ICON "${ICON}"
!define MUI_UNICON "${ICON}"
!define MUI_ABORTWARNING
!define MUI_DIRECTORYPAGE_TEXT_TOP "Pick a folder on your fastest SSD with at least 40 GB free. The shader and texture cache is kept there too.$\r$\n$\r$\nUpdating? Keep the same folder: your saves and settings stay."
!define MUI_FINISHPAGE_RUN "$INSTDIR\vannum-launcher.exe"
!define MUI_FINISHPAGE_RUN_TEXT "Open Vannum"

!insertmacro MUI_PAGE_DIRECTORY
!insertmacro MUI_PAGE_INSTFILES
!insertmacro MUI_PAGE_FINISH
!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES
!insertmacro MUI_LANGUAGE "English"

; A running program cannot be opened for writing.
!macro NeedsClosed FILE
  ${If} ${FileExists} "$INSTDIR\${FILE}"
    ClearErrors
    FileOpen $0 "$INSTDIR\${FILE}" a
    ${If} ${Errors}
      StrCpy $1 "open"
    ${Else}
      FileClose $0
    ${EndIf}
  ${EndIf}
!macroend

!macro CheckClosed
  ${Do}
    StrCpy $1 ""
    !insertmacro NeedsClosed "vodka.exe"
    !insertmacro NeedsClosed "victory.exe"
    !insertmacro NeedsClosed "vannum-launcher.exe"
    ${If} $1 == ""
      ${Break}
    ${EndIf}
    MessageBox MB_RETRYCANCEL|MB_ICONEXCLAMATION "Close the game and the Vannum launcher, then press Retry." /SD IDCANCEL IDRETRY +2
    Abort "The game or the launcher is still open."
  ${Loop}
!macroend

Section "Install" SecInstall
  !insertmacro CheckClosed

  ; An older version of ours: its shader files must not stay beside newer ones.
  ${If} ${FileExists} "$INSTDIR\vannum.ini"
    RMDir /r "$INSTDIR\shader-replace"
    Delete "$INSTDIR\vannum-previous.ini"
    Rename "$INSTDIR\vannum.ini" "$INSTDIR\vannum-previous.ini"
  ${EndIf}

  SetOutPath "$INSTDIR"
  File /r "${PAYLOAD}\*.*"
  WriteUninstaller "$INSTDIR\Uninstall.exe"
  SectionGetSize ${SecInstall} $0

  WriteRegStr HKCU "${APPKEY}" "InstallDir" "$INSTDIR"
  WriteRegStr HKCU "${UNKEY}" "DisplayName" "${APP}"
  WriteRegStr HKCU "${UNKEY}" "DisplayVersion" "${VERSION}"
  WriteRegStr HKCU "${UNKEY}" "Publisher" "Larp-Vannum"
  WriteRegStr HKCU "${UNKEY}" "DisplayIcon" "$INSTDIR\vannum-launcher.exe,0"
  WriteRegStr HKCU "${UNKEY}" "InstallLocation" "$INSTDIR"
  WriteRegStr HKCU "${UNKEY}" "UninstallString" '"$INSTDIR\Uninstall.exe"'
  WriteRegStr HKCU "${UNKEY}" "QuietUninstallString" '"$INSTDIR\Uninstall.exe" /S'
  WriteRegDWORD HKCU "${UNKEY}" "NoModify" 1
  WriteRegDWORD HKCU "${UNKEY}" "NoRepair" 1
  WriteRegDWORD HKCU "${UNKEY}" "EstimatedSize" $0

  CreateDirectory "$SMPROGRAMS\Vannum"
  CreateShortCut "$SMPROGRAMS\Vannum\Vannum.lnk" "$INSTDIR\vannum-launcher.exe"
  CreateShortCut "$SMPROGRAMS\Vannum\Vannum - measuring on.lnk" "$INSTDIR\MEASURE-ON.cmd"
  CreateShortCut "$SMPROGRAMS\Vannum\Vannum - measuring off.lnk" "$INSTDIR\MEASURE-OFF.cmd"
  CreateShortCut "$SMPROGRAMS\Vannum\Vannum - measure LarpCity.lnk" "$INSTDIR\MEASURE-LARPCITY.cmd"
  CreateShortCut "$SMPROGRAMS\Vannum\Vannum - collect logs.lnk" "$INSTDIR\COLLECT-LOGS.cmd"
  CreateShortCut "$SMPROGRAMS\Vannum\Uninstall Vannum.lnk" "$INSTDIR\Uninstall.exe"
  CreateShortCut "$DESKTOP\Vannum.lnk" "$INSTDIR\vannum-launcher.exe"
SectionEnd

Section "Uninstall"
  !insertmacro CheckClosed
  Delete "$DESKTOP\Vannum.lnk"
  Delete "$SMPROGRAMS\Vannum\*.lnk"
  RMDir "$SMPROGRAMS\Vannum"

  ; What the installer wrote, then what the programs made and can make again.
  !include "${UNINSTALL_FILES}"
  RMDir /r "$INSTDIR\cache"
  RMDir /r "$INSTDIR\logs"
  RMDir /r "$INSTDIR\D3D12"
  RMDir /r "$INSTDIR\fsr"
  RMDir /r "$INSTDIR\xess"
  Delete "$INSTDIR\SDL3.dll"
  Delete "$INSTDIR\sdl3-license.txt"
  Delete "$INSTDIR\measure.txt"
  Delete "$INSTDIR\vannum-previous.ini"

  MessageBox MB_YESNO|MB_ICONQUESTION|MB_DEFBUTTON2 "Also delete your saves and settings in this folder?$\r$\n$\r$\n$INSTDIR\data" /SD IDNO IDNO keep
    RMDir /r "$INSTDIR\data"
  keep:
  Delete "$INSTDIR\Uninstall.exe"
  RMDir "$INSTDIR"
  DeleteRegKey HKCU "${UNKEY}"
  DeleteRegKey HKCU "${APPKEY}"
SectionEnd
