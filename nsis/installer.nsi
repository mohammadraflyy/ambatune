; Per-user installer for Ambatune 2. It installs over a Tauri v0.x install: same folder
; ($LOCALAPPDATA\Ambatune), same Uninstall and manufacturer keys and same MainBinaryName (ambatune.exe),
; and it understands the switches the v0.x Tauri updater and v2's own updater
; pass: /P (passive), /UPDATE, /R (start the app when done), /ARGS ... (ignored here).
; Build: makensis /DVERSION=2.0.0 /DSRC=<staging dir> /DOUT=<setup.exe> installer.nsi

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
Icon "${SRC}\icon.ico"
UninstallIcon "${SRC}\icon.ico"
VIProductVersion "${VIVERSION}"
VIAddVersionKey "ProductName" "${PRODUCTNAME}"
VIAddVersionKey "ProductVersion" "${VERSION}"
VIAddVersionKey "FileVersion" "${VERSION}"
VIAddVersionKey "CompanyName" "${MANUFACTURER}"
VIAddVersionKey "FileDescription" "${PRODUCTNAME} installer"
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
  ; The updater has just exited the app; make sure it is gone before overwriting. Up to 2.1 the
  ; server ran as its own ambatune-server.exe; since 2.2 it runs inside the app, so the old file goes.
  nsExec::Exec 'taskkill /F /IM ${MAINBINARYNAME}.exe'
  nsExec::Exec 'taskkill /F /IM ambatune-server.exe'
  Sleep 500
  Delete "$INSTDIR\ambatune-server.exe"
  File "/oname=${MAINBINARYNAME}.exe" "${SRC}\ambatune-v2.exe"
  ; yt-dlp and deno are not shipped: the app downloads them into runtime\ on first launch (or moves
  ; the copies an older install left here). An update leaves runtime\ alone.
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
  RMDir /r "$INSTDIR\runtime"
  Delete "$INSTDIR\uninstall.exe"
  RMDir "$INSTDIR"
  Delete "$SMPROGRAMS\${PRODUCTNAME}.lnk"
  DeleteRegKey HKCU "${UNINSTKEY}"
  DeleteRegKey HKCU "${MANUPRODUCTKEY}"
  ; The user's library in %APPDATA%\app.tunebox.desktop is deliberately kept.
SectionEnd
