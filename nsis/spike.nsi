; Minimal per-user installer for the v2 spike. It installs over a Tauri v0.x install:
; same folder ($LOCALAPPDATA\Ambatune), same Uninstall and manufacturer keys, same
; MainBinaryName (ambatune.exe), and it understands the switches the Tauri updater passes:
; /P (passive), /UPDATE, /R (restart the app when done), /ARGS ... (ignored here).
; Build: makensis /DVERSION=0.5.0-spike.1 /DSRC=<staging dir> /DOUT=<setup.exe> spike.nsi

Unicode true
!include "FileFunc.nsh"
!include "LogicLib.nsh"

; Overridable (/DPRODUCTNAME=... /DMAINBINARYNAME=...) so the install-over test can target an
; isolated copy of v0.x instead of the user's real install.
!ifndef PRODUCTNAME
  !define PRODUCTNAME "Ambatune"
!endif
!define MANUFACTURER "tunebox"
!ifndef MAINBINARYNAME
  !define MAINBINARYNAME "ambatune"
!endif
!define UNINSTKEY "Software\Microsoft\Windows\CurrentVersion\Uninstall\${PRODUCTNAME}"
!define MANUPRODUCTKEY "Software\${MANUFACTURER}\${PRODUCTNAME}"

Name "${PRODUCTNAME}"
OutFile "${OUT}"
InstallDir "$LOCALAPPDATA\${PRODUCTNAME}"
RequestExecutionLevel user
SetCompressor /SOLID lzma
ShowInstDetails nevershow

Var Passive
Var Restart

Function .onInit
  ${GetParameters} $0
  StrCpy $Passive 0
  StrCpy $Restart 0
  ClearErrors
  ${GetOptions} $0 "/P" $1
  ${IfNot} ${Errors}
    StrCpy $Passive 1
  ${EndIf}
  ClearErrors
  ${GetOptions} $0 "/R" $1
  ${IfNot} ${Errors}
    StrCpy $Restart 1
  ${EndIf}
  ${If} $Passive = 1
    SetAutoClose true
  ${EndIf}
FunctionEnd

Section Install
  SetOutPath $INSTDIR
  ; The updater has just exited the app; make sure it and its server are gone before overwriting.
  nsExec::Exec 'taskkill /F /IM ${MAINBINARYNAME}.exe'
  nsExec::Exec 'taskkill /F /IM ambatune-server.exe'
  Sleep 500
  File "/oname=${MAINBINARYNAME}.exe" "${SRC}\ambatune-v2.exe"
  File "${SRC}\ambatune-server.exe"
  File "${SRC}\yt-dlp.exe"
  File "${SRC}\deno.exe"
  WriteUninstaller "$INSTDIR\uninstall.exe"

  WriteRegStr HKCU "${MANUPRODUCTKEY}" "" $INSTDIR
  WriteRegStr HKCU "${UNINSTKEY}" "MainBinaryName" "${MAINBINARYNAME}.exe"
  WriteRegStr HKCU "${UNINSTKEY}" "DisplayName" "${PRODUCTNAME}"
  WriteRegStr HKCU "${UNINSTKEY}" "DisplayIcon" "$\"$INSTDIR\${MAINBINARYNAME}.exe$\""
  WriteRegStr HKCU "${UNINSTKEY}" "DisplayVersion" "${VERSION}"
  WriteRegStr HKCU "${UNINSTKEY}" "Publisher" "${MANUFACTURER}"
  WriteRegStr HKCU "${UNINSTKEY}" "InstallLocation" "$\"$INSTDIR$\""
  WriteRegStr HKCU "${UNINSTKEY}" "UninstallString" "$\"$INSTDIR\uninstall.exe$\""
  WriteRegDWORD HKCU "${UNINSTKEY}" "NoModify" "1"
  WriteRegDWORD HKCU "${UNINSTKEY}" "NoRepair" "1"
  ${GetSize} "$INSTDIR" "/S=0K" $0 $1 $2
  WriteRegDWORD HKCU "${UNINSTKEY}" "EstimatedSize" "$0"

  CreateShortcut "$SMPROGRAMS\${PRODUCTNAME}.lnk" "$INSTDIR\${MAINBINARYNAME}.exe"
SectionEnd

Function .onInstSuccess
  ${If} $Restart = 1
    Exec '"$INSTDIR\${MAINBINARYNAME}.exe"'
  ${EndIf}
FunctionEnd

Section Uninstall
  nsExec::Exec 'taskkill /F /IM ${MAINBINARYNAME}.exe'
  nsExec::Exec 'taskkill /F /IM ambatune-server.exe'
  Delete "$INSTDIR\${MAINBINARYNAME}.exe"
  Delete "$INSTDIR\ambatune-server.exe"
  Delete "$INSTDIR\yt-dlp.exe"
  Delete "$INSTDIR\deno.exe"
  Delete "$INSTDIR\uninstall.exe"
  RMDir "$INSTDIR"
  Delete "$SMPROGRAMS\${PRODUCTNAME}.lnk"
  DeleteRegKey HKCU "${UNINSTKEY}"
  DeleteRegKey HKCU "${MANUPRODUCTKEY}"
  ; The user's library in %APPDATA%\app.tunebox.desktop is deliberately kept.
SectionEnd
