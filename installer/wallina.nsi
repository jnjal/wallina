; Wallina NSIS installer — build: makensis /DVERSION=0.3.1 installer/wallina.nsi
; Expects the release binary at target/x86_64-pc-windows-gnu/release/wallina.exe
; (override with /DEXE=path\to\wallina.exe).
Unicode True
!include "MUI2.nsh"

!ifndef VERSION
  !define VERSION "0.3.1"
!endif
!ifndef EXE
  !define EXE "..\target\x86_64-pc-windows-gnu\release\wallina.exe"
!endif

Name "Wallina"
OutFile "Wallina-${VERSION}-setup.exe"
Icon "..\assets\icon.ico"
UninstallIcon "..\assets\icon.ico"
InstallDir "$PROGRAMFILES64\Wallina"
RequestExecutionLevel admin
SetCompressor /SOLID lzma

!define MUI_ICON "..\assets\icon.ico"
!define MUI_UNICON "..\assets\icon.ico"
!define MUI_ABORTWARNING
!insertmacro MUI_PAGE_WELCOME
!insertmacro MUI_PAGE_DIRECTORY
!insertmacro MUI_PAGE_INSTFILES
!define MUI_FINISHPAGE_RUN "$INSTDIR\wallina.exe"
!insertmacro MUI_PAGE_FINISH
!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES
!insertmacro MUI_LANGUAGE "English"

VIProductVersion "${VERSION}.0"
VIAddVersionKey "ProductName" "Wallina"
VIAddVersionKey "FileVersion" "${VERSION}"
VIAddVersionKey "ProductVersion" "${VERSION}"

Section "Install"
  SetOutPath "$INSTDIR"
  File "${EXE}"
  File /nonfatal "WebView2Loader.dll"
  ; WebView2 runtime is required by Dioxus desktop; most Windows 10/11
  ; systems already have it. If missing, the app will prompt via WebView2.
  FileOpen $0 "$INSTDIR\version.txt" w
  FileWrite $0 "${VERSION}"
  FileClose $0
  WriteUninstaller "$INSTDIR\uninstall.exe"
  CreateShortcut "$DESKTOP\Wallina.lnk" "$INSTDIR\wallina.exe"
  CreateDirectory "$SMPROGRAMS\Wallina"
  CreateShortcut "$SMPROGRAMS\Wallina\Wallina.lnk" "$INSTDIR\wallina.exe"
  CreateShortcut "$SMPROGRAMS\Wallina\Uninstall.lnk" "$INSTDIR\uninstall.exe"
  WriteRegStr HKLM "Software\Microsoft\Windows\CurrentVersion\Uninstall\Wallina" "DisplayName" "Wallina"
  WriteRegStr HKLM "Software\Microsoft\Windows\CurrentVersion\Uninstall\Wallina" "DisplayVersion" "${VERSION}"
  WriteRegStr HKLM "Software\Microsoft\Windows\CurrentVersion\Uninstall\Wallina" "UninstallString" "$INSTDIR\uninstall.exe"
  WriteRegStr HKLM "Software\Microsoft\Windows\CurrentVersion\Uninstall\Wallina" "InstallLocation" "$INSTDIR"
SectionEnd

Section "Uninstall"
  Delete "$INSTDIR\wallina.exe"
  Delete "$INSTDIR\WebView2Loader.dll"
  Delete "$INSTDIR\version.txt"
  Delete "$INSTDIR\uninstall.exe"
  RMDir "$INSTDIR"
  Delete "$DESKTOP\Wallina.lnk"
  Delete "$SMPROGRAMS\Wallina\Wallina.lnk"
  Delete "$SMPROGRAMS\Wallina\Uninstall.lnk"
  RMDir "$SMPROGRAMS\Wallina"
  DeleteRegKey HKLM "Software\Microsoft\Windows\CurrentVersion\Uninstall\Wallina"
  DeleteRegValue HKCU "Software\Microsoft\Windows\CurrentVersion\Run" "Wallina"
SectionEnd
