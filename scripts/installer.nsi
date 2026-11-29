Unicode true
!include "MUI2.nsh"
!include "LogicLib.nsh"
!include "x64.nsh"
!include "WinVer.nsh"

!ifndef APP_VERSION
  !error "APP_VERSION must be set by the packaging script"
!endif
!ifndef PACKAGE_DIR
  !error "PACKAGE_DIR must be set by the packaging script"
!endif
!ifndef OUTPUT_FILE
  !error "OUTPUT_FILE must be set by the packaging script"
!endif

Name "Discord DPI"
OutFile "${OUTPUT_FILE}"
InstallDir "$PROGRAMFILES64\Discord DPI"
RequestExecutionLevel admin
SetCompressor /SOLID lzma
BrandingText "Discord DPI ${APP_VERSION}"
VIProductVersion "${APP_VERSION}.0"
VIAddVersionKey "ProductName" "Discord DPI"
VIAddVersionKey "FileDescription" "Discord DPI Kurulumu"
VIAddVersionKey "FileVersion" "${APP_VERSION}"
VIAddVersionKey "LegalCopyright" "Discord DPI contributors"
Icon "..\assets\discord-dpi.ico"
UninstallIcon "..\assets\discord-dpi.ico"

!define UNINSTALL_KEY "Software\Microsoft\Windows\CurrentVersion\Uninstall\DiscordDPI"
!define RUN_KEY "Software\Microsoft\Windows\CurrentVersion\Run"
!define MUI_ABORTWARNING
!define MUI_FINISHPAGE_TEXT "Discord DPI kuruldu.$\r$\n$\r$\nBaşlat menüsünden Discord DPI'yi aç. İlk kullanımda uygulamadaki bileşen ve sürücü adımlarını tamamla.$\r$\n$\r$\nGünlük kullanımda yönetici izni gerekmez."
!insertmacro MUI_PAGE_WELCOME
!insertmacro MUI_PAGE_LICENSE "..\LICENSE"
!insertmacro MUI_PAGE_COMPONENTS
!insertmacro MUI_PAGE_DIRECTORY
!insertmacro MUI_PAGE_INSTFILES
!insertmacro MUI_PAGE_FINISH
!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES
!insertmacro MUI_LANGUAGE "Turkish"
!insertmacro MUI_LANGUAGE "English"

!macro RequireClosed
  System::Call 'kernel32::OpenMutexW(i 0x100000, i 0, w "Local\DiscordDPI-0.1") p.r0'
  ${If} $0 != 0
    System::Call 'kernel32::CloseHandle(p r0)'
    MessageBox MB_OK|MB_ICONEXCLAMATION "Discord DPI açık. Tepsi menüsünden 'Çıkış ve bağlantıyı kes' seçeneğiyle kapatıp kurulumu / kaldırmayı yeniden çalıştır." /SD IDOK
    Abort
  ${EndIf}
!macroend

Function .onInit
  ${IfNot} ${IsNativeAMD64}
    MessageBox MB_OK|MB_ICONSTOP "Bu paket Windows x64 içindir. ARM64 desteklenmiyor." /SD IDOK
    Abort
  ${EndIf}
  ${IfNot} ${AtLeastWin10}
    MessageBox MB_OK|MB_ICONSTOP "Windows 10 veya 11 gerekiyor." /SD IDOK
    Abort
  ${EndIf}
  SetRegView 64
  SetShellVarContext all
  ReadRegStr $0 HKLM "${UNINSTALL_KEY}" "InstallLocation"
  ${If} $0 != ""
    StrCpy $INSTDIR $0
  ${EndIf}
  !insertmacro RequireClosed
FunctionEnd

Section "Discord DPI (gerekli)" SEC_APP
  SectionIn RO
  SetOutPath "$INSTDIR"
  File "${PACKAGE_DIR}\discord-dpi.exe"
  File "${PACKAGE_DIR}\README.md"
  File "${PACKAGE_DIR}\LICENSE"
  File "${PACKAGE_DIR}\THIRD_PARTY.md"
  File "${PACKAGE_DIR}\SHA256.txt"
  WriteUninstaller "$INSTDIR\Uninstall.exe"
  CreateDirectory "$SMPROGRAMS\Discord DPI"
  CreateShortcut "$SMPROGRAMS\Discord DPI\Discord DPI.lnk" "$INSTDIR\discord-dpi.exe"
  WriteRegStr HKLM "${UNINSTALL_KEY}" "DisplayName" "Discord DPI"
  WriteRegStr HKLM "${UNINSTALL_KEY}" "DisplayVersion" "${APP_VERSION}"
  WriteRegStr HKLM "${UNINSTALL_KEY}" "Publisher" "Discord DPI contributors"
  WriteRegStr HKLM "${UNINSTALL_KEY}" "InstallLocation" "$INSTDIR"
  WriteRegStr HKLM "${UNINSTALL_KEY}" "UninstallString" '$\"$INSTDIR\Uninstall.exe$\"'
  WriteRegStr HKLM "${UNINSTALL_KEY}" "QuietUninstallString" '$\"$INSTDIR\Uninstall.exe$\" /S'
  WriteRegStr HKLM "${UNINSTALL_KEY}" "DisplayIcon" "$INSTDIR\discord-dpi.exe"
  WriteRegDWORD HKLM "${UNINSTALL_KEY}" "NoModify" 1
  WriteRegDWORD HKLM "${UNINSTALL_KEY}" "NoRepair" 1
SectionEnd

Section /o "Masaüstü kısayolu" SEC_DESKTOP
  CreateShortcut "$DESKTOP\Discord DPI.lnk" "$INSTDIR\discord-dpi.exe"
SectionEnd

Function un.onInit
  SetRegView 64
  SetShellVarContext all
  !insertmacro RequireClosed
FunctionEnd

Section "Uninstall"
  ; Remove only startup entries pointing at this installation. Also cover
  ; currently loaded user hives when UAC uses a different administrator account.
  StrCpy $2 '$\"$INSTDIR\discord-dpi.exe$\" --autostart'
  ReadRegStr $3 HKCU "${RUN_KEY}" "DiscordDPI"
  ${If} $3 == $2
    DeleteRegValue HKCU "${RUN_KEY}" "DiscordDPI"
  ${EndIf}
  StrCpy $0 0
  ${Do}
    EnumRegKey $1 HKU "" $0
    ${If} $1 == ""
      ${ExitDo}
    ${EndIf}
    IntOp $0 $0 + 1
    ReadRegStr $3 HKU "$1\${RUN_KEY}" "DiscordDPI"
    ${If} $3 == $2
      DeleteRegValue HKU "$1\${RUN_KEY}" "DiscordDPI"
    ${EndIf}
  ${Loop}
  Delete "$SMPROGRAMS\Discord DPI\Discord DPI.lnk"
  RMDir "$SMPROGRAMS\Discord DPI"
  Delete "$DESKTOP\Discord DPI.lnk"
  Delete "$INSTDIR\discord-dpi.exe"
  Delete "$INSTDIR\README.md"
  Delete "$INSTDIR\LICENSE"
  Delete "$INSTDIR\THIRD_PARTY.md"
  Delete "$INSTDIR\SHA256.txt"
  Delete "$INSTDIR\Uninstall.exe"
  RMDir "$INSTDIR"
  DeleteRegKey HKLM "${UNINSTALL_KEY}"
  ; Preserve user settings and shared Windows Packet Filter / ProxiFyre installs.
SectionEnd
