Unicode true
!include "MUI2.nsh"
Name "RustCode"
OutFile "..\RustCode-Setup.exe"
InstallDir "$LOCALAPPDATA\Programs\RustCode"
RequestExecutionLevel user
!define MUI_ICON "..\assets\icon.ico"
!define MUI_UNICON "..\assets\icon.ico"
!define KEY "Software\Microsoft\Windows\CurrentVersion\Uninstall\RustCode"
!define MUI_FINISHPAGE_RUN "$INSTDIR\RustCode.exe"
!insertmacro MUI_PAGE_WELCOME
!insertmacro MUI_PAGE_DIRECTORY
!insertmacro MUI_PAGE_INSTFILES
!insertmacro MUI_PAGE_FINISH
!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES
!insertmacro MUI_LANGUAGE "English"

Section
  SetOutPath "$INSTDIR"
  File /oname=RustCode.exe "..\target\x86_64-pc-windows-gnu\release\rustcode.exe"
  WriteUninstaller "$INSTDIR\Uninstall.exe"
  CreateShortcut "$SMPROGRAMS\RustCode.lnk" "$INSTDIR\RustCode.exe"
  CreateShortcut "$DESKTOP\RustCode.lnk" "$INSTDIR\RustCode.exe"
  WriteRegStr HKCU "${KEY}" "DisplayName" "RustCode"
  WriteRegStr HKCU "${KEY}" "DisplayIcon" "$INSTDIR\RustCode.exe"
  WriteRegStr HKCU "${KEY}" "DisplayVersion" "0.1.0"
  WriteRegStr HKCU "${KEY}" "UninstallString" '"$INSTDIR\Uninstall.exe"'
SectionEnd

# remove only our own files, never the whole folder the user may have chosen
Section "Uninstall"
  Delete "$INSTDIR\RustCode.exe"
  Delete "$INSTDIR\Uninstall.exe"
  RMDir "$INSTDIR"
  Delete "$SMPROGRAMS\RustCode.lnk"
  Delete "$DESKTOP\RustCode.lnk"
  DeleteRegKey HKCU "${KEY}"
SectionEnd
