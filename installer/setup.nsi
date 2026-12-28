Unicode true
RequestExecutionLevel user
SetCompressor /SOLID lzma
!include "MUI2.nsh"
!include "x64.nsh"

!define MUI_ICON "..\backend\jht.ico"
!define MUI_UNICON "..\backend\jht.ico"
!define APP "仓库管理平台"
!define EXE "StockFlow.exe"
!define ARP "Software\Microsoft\Windows\CurrentVersion\Uninstall\StockFlow"
Name "${APP}"
OutFile "..\release\StockFlow-Setup.exe"
InstallDir "$LOCALAPPDATA\Programs\StockFlow"
VIProductVersion "${APP_VERSION}.0"
VIAddVersionKey "ProductName" "${APP}"
VIAddVersionKey "FileDescription" "${APP} 安装程序"
VIAddVersionKey "FileVersion" "${APP_VERSION}"
VIAddVersionKey "ProductVersion" "${APP_VERSION}"

!insertmacro MUI_PAGE_WELCOME
!insertmacro MUI_PAGE_INSTFILES
!define MUI_FINISHPAGE_RUN "$INSTDIR\${EXE}"
!insertmacro MUI_PAGE_FINISH
!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES
!insertmacro MUI_UNPAGE_FINISH
!insertmacro MUI_LANGUAGE "SimpChinese"

Function .onInit
  ${IfNot} ${RunningX64}
    MessageBox MB_OK|MB_ICONSTOP "请使用 64 位 Windows。" /SD IDOK
    Abort
  ${EndIf}
FunctionEnd

; Check the actual installed executable, since other apps share the tray window class.
!macro RequireClosed
  IfFileExists "$INSTDIR\${EXE}" 0 ready
  retry:
    System::Call 'kernel32::CreateFileW(w "$INSTDIR\${EXE}", i 0x40000000, i 0, p 0, i 3, i 0, p 0) p.r0'
    StrCmp $0 -1 busy
    System::Call 'kernel32::CloseHandle(p r0)'
    Goto ready
  busy:
    MessageBox MB_RETRYCANCEL|MB_ICONEXCLAMATION "程序文件被占用或不可写。请从系统托盘退出程序并检查目录权限，然后重试。" /SD IDCANCEL IDRETRY retry
    Abort
  ready:
!macroend

Section "Install"
  !insertmacro RequireClosed
  SetOutPath "$INSTDIR"
  SetOverwrite on
  File /oname=${EXE} "..\backend\target\x86_64-pc-windows-msvc\release\stockflow.exe"
  WriteUninstaller "$INSTDIR\Uninstall.exe"
  CreateShortcut "$DESKTOP\${APP}.lnk" "$INSTDIR\${EXE}" "" "$INSTDIR\${EXE}" 0
  CreateShortcut "$SMPROGRAMS\${APP}.lnk" "$INSTDIR\${EXE}" "" "$INSTDIR\${EXE}" 0
  WriteRegStr HKCU "${ARP}" "DisplayName" "${APP}"
  WriteRegStr HKCU "${ARP}" "DisplayVersion" "${APP_VERSION}"
  WriteRegStr HKCU "${ARP}" "DisplayIcon" "$INSTDIR\${EXE}"
  WriteRegStr HKCU "${ARP}" "InstallLocation" "$INSTDIR"
  WriteRegStr HKCU "${ARP}" "UninstallString" '"$INSTDIR\Uninstall.exe"'
  WriteRegDWORD HKCU "${ARP}" "NoModify" 1
  WriteRegDWORD HKCU "${ARP}" "NoRepair" 1
SectionEnd

Section "Uninstall"
  !insertmacro RequireClosed
  Delete "$INSTDIR\${EXE}"
  IfFileExists "$INSTDIR\${EXE}" 0 removed
    Abort "无法删除程序文件，请退出托盘程序后重试。"
  removed:
  Delete "$DESKTOP\${APP}.lnk"
  Delete "$SMPROGRAMS\${APP}.lnk"
  DeleteRegKey HKCU "${ARP}"
  Delete "$INSTDIR\Uninstall.exe"
  ; Leave config, data, logs and backups in place.
  RMDir "$INSTDIR"
SectionEnd
