Unicode true
RequestExecutionLevel user
SetCompressor /SOLID lzma
!include "MUI2.nsh"
!define APP "JSONinja Rune Beta"
!define UNINSTALL "Software\Microsoft\Windows\CurrentVersion\Uninstall\JSONinjaRune"
Name "${APP}"
InstallDir "$LOCALAPPDATA\Programs\JSONinja Rune"
OutFile "${OUTPUT}"
ManifestDPIAware true
; Artwork comes from artwork.py. MUI ignores the plain Icon commands.
!define MUI_ICON "..\..\src-tauri\icons\icon.ico"
!define MUI_UNICON "..\..\src-tauri\icons\icon.ico"
!define MUI_WELCOMEFINISHPAGE_BITMAP "installer-side.bmp"
BrandingText "DAB Worx Inc."
VIProductVersion "3.0.0.3"
VIAddVersionKey "ProductName" "${APP}"
VIAddVersionKey "CompanyName" "DAB Worx Inc."
VIAddVersionKey "LegalCopyright" "DAB Worx Inc."
VIAddVersionKey "FileDescription" "${APP} Setup"
VIAddVersionKey "FileVersion" "${VERSION}"
!uninstfinalize 'pwsh -NoProfile -File "..\windows\sign.ps1" "%1"' = 0
!insertmacro MUI_PAGE_WELCOME
!insertmacro MUI_PAGE_INSTFILES
!define MUI_FINISHPAGE_RUN "$INSTDIR\jsoninja-rune.exe"
!insertmacro MUI_PAGE_FINISH
!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES
!insertmacro MUI_LANGUAGE "English"

Var Moved

; Put the previous app back when the new one could not be written.
Function .onInstFailed
  StrCmp $Moved 1 0 done
  IfFileExists "$INSTDIR\jsoninja-rune.old" 0 done
    Delete "$INSTDIR\jsoninja-rune.exe"
    Rename "$INSTDIR\jsoninja-rune.old" "$INSTDIR\jsoninja-rune.exe"
  done:
FunctionEnd

Section "Install"
  SetShellVarContext current
  SetOutPath "$INSTDIR"
  SetOverwrite on
  ; Windows can keep a closed Rune's process, and its locked exe, for minutes. A locked exe can
  ; still be renamed, so move it aside. The app deletes the leftover on a later start.
  Delete "$INSTDIR\jsoninja-rune.old"
  ClearErrors
  IfFileExists "$INSTDIR\jsoninja-rune.exe" 0 +2
    Rename "$INSTDIR\jsoninja-rune.exe" "$INSTDIR\jsoninja-rune.old"
  IfErrors failed
  StrCpy $Moved 1
  File "${SIGNED_EXE}"
  IfErrors 0 copied
  failed:
    MessageBox MB_OK|MB_ICONSTOP "Setup could not replace JSONinja Rune. Close it, wait a few minutes and try again." /SD IDOK
    Abort
  copied:
  StrCpy $Moved 0
  Delete "$INSTDIR\jsoninja-rune.old"
  WriteUninstaller "$INSTDIR\Uninstall.exe"
  CreateShortcut "$SMPROGRAMS\${APP}.lnk" "$INSTDIR\jsoninja-rune.exe"
  WriteRegStr HKCU "${UNINSTALL}" "DisplayName" "${APP}"
  WriteRegStr HKCU "${UNINSTALL}" "DisplayVersion" "${VERSION}"
  WriteRegStr HKCU "${UNINSTALL}" "Publisher" "DAB Worx Inc."
  WriteRegStr HKCU "${UNINSTALL}" "InstallLocation" "$INSTDIR"
  WriteRegStr HKCU "${UNINSTALL}" "DisplayIcon" "$INSTDIR\jsoninja-rune.exe"
  WriteRegStr HKCU "${UNINSTALL}" "UninstallString" '"$INSTDIR\Uninstall.exe"'
  WriteRegDWORD HKCU "${UNINSTALL}" "NoModify" 1
  WriteRegDWORD HKCU "${UNINSTALL}" "NoRepair" 1
  ; Windows caches icons by path, so an update keeps showing the previous one until told.
  System::Call 'shell32::SHChangeNotify(i 0x2000, i 0x1005, w "$INSTDIR\jsoninja-rune.exe", p 0)'
  System::Call 'shell32::SHChangeNotify(i 0x2000, i 0x1005, w "$SMPROGRAMS\${APP}.lnk", p 0)'
  System::Call 'shell32::SHChangeNotify(i 0x08000000, i 0x1000, p 0, p 0)'
SectionEnd

Section "Uninstall"
  SetShellVarContext current
  ExecWait '"$INSTDIR\jsoninja-rune.exe" --unregister-rune'
  ClearErrors
  Delete "$INSTDIR\jsoninja-rune.exe"
  IfErrors 0 +3
    MessageBox MB_OK|MB_ICONSTOP "Close JSONinja Rune and try again." /SD IDOK
    Abort
  Delete "$INSTDIR\jsoninja-rune.old"
  Delete "$SMPROGRAMS\${APP}.lnk"
  DeleteRegKey HKCU "${UNINSTALL}"
  Delete "$INSTDIR\Uninstall.exe"
  RMDir "$INSTDIR"
SectionEnd
