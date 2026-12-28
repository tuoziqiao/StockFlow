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
OutFile "..\release\${OUTPUT_FILE}"
InstallDir "$LOCALAPPDATA\Programs\StockFlow"
InstallDirRegKey HKCU "${ARP}" "InstallLocation"
Var PreviousDir
Var CheckDir
VIProductVersion "${APP_VERSION}.0"
VIAddVersionKey "ProductName" "${APP}"
VIAddVersionKey "FileDescription" "${APP} 安装程序"
VIAddVersionKey "FileVersion" "${APP_VERSION}"
VIAddVersionKey "ProductVersion" "${APP_VERSION}"

!insertmacro MUI_PAGE_WELCOME
!define MUI_DIRECTORYPAGE_TEXT_TOP "请选择当前用户可写的本地专用目录。配置和仓库数据保存在程序目录中，升级请保留原路径。"
!define MUI_PAGE_CUSTOMFUNCTION_LEAVE CheckDirectory
!insertmacro MUI_PAGE_DIRECTORY
!insertmacro MUI_PAGE_INSTFILES
!define MUI_FINISHPAGE_RUN "$INSTDIR\${EXE}"
!insertmacro MUI_PAGE_FINISH
!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES
!insertmacro MUI_UNPAGE_FINISH
!insertmacro MUI_LANGUAGE "SimpChinese"

Function .onInit
  ReadRegStr $PreviousDir HKCU "${ARP}" "InstallLocation"
  ${IfNot} ${RunningX64}
    MessageBox MB_OK|MB_ICONSTOP "请使用 64 位 Windows。" /SD IDOK
    Abort
  ${EndIf}
FunctionEnd

Function CheckDirectory
  StrCpy $0 $INSTDIR 3
  System::Call 'kernel32::GetDriveTypeW(w r0) i.r1'
  ${If} $1 != 2
  ${AndIf} $1 != 3
    MessageBox MB_OK|MB_ICONSTOP "请选择本地磁盘上的目录。" /SD IDOK
    Abort
  ${EndIf}
  IfFileExists "$INSTDIR\${EXE}" checkUpgrade
  IfFileExists "$INSTDIR\Uninstall.exe" 0 checkUpgrade
    MessageBox MB_OK|MB_ICONSTOP "此目录已有其他卸载程序，请选择独立目录。" /SD IDOK
    Abort
  checkUpgrade:
  ${If} $PreviousDir != ""
  ${AndIf} $PreviousDir != $INSTDIR
    IfFileExists "$INSTDIR\data" conflict
    IfFileExists "$INSTDIR\config.toml" conflict
    IfFileExists "$INSTDIR\.stockflow-transfer" conflict
    IfFileExists "$INSTDIR\${EXE}" conflict
    MessageBox MB_OK|MB_ICONINFORMATION "将自动迁移 $PreviousDir 中的仓库数据库和配置。原文件保留，请在升级后使用新快捷方式启动。" /SD IDOK
    Goto accepted
    conflict:
      MessageBox MB_OK|MB_ICONSTOP "目标目录已有程序、数据、配置或未完成的迁移。为避免覆盖，请选择空目录或原安装目录。" /SD IDOK
      Abort
  ${EndIf}
  accepted:
  ClearErrors
  CreateDirectory "$INSTDIR"
  IfErrors unwritable
  GetTempFileName $0 "$INSTDIR"
  IfErrors unwritable
  Delete "$0"
  IfErrors unwritable
  Return
  unwritable:
    MessageBox MB_OK|MB_ICONSTOP "无法在所选目录创建或删除文件，请选择当前用户可写的目录。" /SD IDOK
    Abort
FunctionEnd

; Match the tray window by executable path. WM_QUIT ends GetMessageW and
; returns through the same service shutdown and database close as tray Exit.
Function StopRunningApp
  scan:
    StrCpy $0 0
  nextWindow:
    System::Call 'user32::FindWindowExW(p 0, p r0, w "tray_icon_app", p 0) p.r0'
    StrCmp $0 0 done
    System::Call 'user32::GetWindowThreadProcessId(p r0, *i .r2) i.r1'
    StrCmp $1 0 nextWindow
    ; SYNCHRONIZE | PROCESS_QUERY_LIMITED_INFORMATION
    System::Call 'kernel32::OpenProcess(i 0x101000, i 0, i r2) p.r3'
    StrCmp $3 0 nextWindow
    System::Call 'kernel32::QueryFullProcessImageNameW(p r3, i 0, w .r4, *i ${NSIS_MAX_STRLEN}) i.r5'
    StrCmp $5 0 skipWindow
    StrCmp $4 "$CheckDir\${EXE}" confirm
  skipWindow:
    System::Call 'kernel32::CloseHandle(p r3)'
    Goto nextWindow
  confirm:
    MessageBox MB_YESNO|MB_DEFBUTTON2|MB_ICONQUESTION "检测到仓库管理平台正在运行。$\r$\n$4$\r$\n退出后局域网用户将暂时无法访问。请确认所有人已保存操作。$\r$\n现在退出并继续安装吗？" /SD IDNO IDNO cancel
    DetailPrint "正在等待仓库服务关闭并释放数据库…"
    System::Call 'kernel32::WaitForSingleObject(p r3, i 0) i.r5'
    StrCmp $5 0 closed
    System::Call 'user32::GetWindowThreadProcessId(p r0, *i .r6) i.r7'
    StrCmp $6 $2 0 waitExit
    StrCmp $7 $1 0 waitExit
    System::Call 'user32::PostThreadMessageW(i r1, i 0x0012, p 0, p 0) i.r5'
    StrCmp $5 0 stalled
  waitExit:
    System::Call 'kernel32::WaitForSingleObject(p r3, i 15000) i.r5'
    StrCmp $5 0 closed
  stalled:
    MessageBox MB_RETRYCANCEL|MB_ICONEXCLAMATION "程序尚未退出。请关闭设置或提示窗口，必要时从托盘退出，再重试。" /SD IDCANCEL IDRETRY waitExit
  cancel:
    System::Call 'kernel32::CloseHandle(p r3)'
    Abort
  closed:
    System::Call 'kernel32::GetExitCodeProcess(p r3, *i .r6) i.r5'
    System::Call 'kernel32::CloseHandle(p r3)'
    StrCmp $5 0 failed
    StrCmp $6 0 scan
  failed:
    MessageBox MB_OK|MB_ICONSTOP "无法确认程序正常退出。请检查程序日志和备份后重新安装。" /SD IDOK
    Abort
  done:
FunctionEnd

; Also catch startup races, inaccessible processes and unrelated file locks.
!macro RequireClosed mode
  retry:
    IfFileExists "$CheckDir\${EXE}" 0 ready
    !if "${mode}" == "install"
      Call StopRunningApp
    !endif
    System::Call 'kernel32::CreateFileW(w "$CheckDir\${EXE}", i 0x40000000, i 0, p 0, i 3, i 0, p 0) p.r0'
    StrCmp $0 -1 busy
    System::Call 'kernel32::CloseHandle(p r0)'
    Goto ready
  busy:
    MessageBox MB_RETRYCANCEL|MB_ICONEXCLAMATION "程序文件被占用或不可写。请从系统托盘退出程序并检查目录权限，然后重试。" /SD IDCANCEL IDRETRY retry
    Abort
  ready:
!macroend

Function PrepareUpgrade
  !insertmacro RequireClosed install
FunctionEnd

Section "Install"
  IfSilent 0 +2
    Call CheckDirectory
  ${If} $PreviousDir != ""
  ${AndIf} $PreviousDir != $INSTDIR
    StrCpy $CheckDir $PreviousDir
    Call PrepareUpgrade
    ; Run the bundled version, never an executable from a user-selected path.
    InitPluginsDir
    SetOutPath "$PLUGINSDIR"
    File /oname=transfer.exe "..\backend\target\x86_64-pc-windows-msvc\release\stockflow.exe"
    DetailPrint "正在迁移数据库和配置，校验数据完整性及库存余额…"
    ClearErrors
    ExecWait '"$PLUGINSDIR\transfer.exe" --relocate "$PreviousDir" "$INSTDIR"' $0
    IfErrors transferFailed
    StrCmp $0 0 transferred
    transferFailed:
      MessageBox MB_OK|MB_ICONSTOP "迁移未完成，安装已停止。原仓库保留在 $PreviousDir。请检查原库、配置、磁盘空间及目录权限。" /SD IDOK
      Abort
    transferred:
    DetailPrint "数据库和配置已迁移。"
  ${EndIf}
  StrCpy $CheckDir $INSTDIR
  Call PrepareUpgrade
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
  StrCpy $CheckDir $INSTDIR
  !insertmacro RequireClosed uninstall
  Delete "$INSTDIR\${EXE}"
  IfFileExists "$INSTDIR\${EXE}" 0 removed
    Abort "无法删除程序文件，请退出托盘程序后重试。"
  removed:
  ReadRegStr $PreviousDir HKCU "${ARP}" "InstallLocation"
  StrCmp $PreviousDir $INSTDIR 0 keepRegistration
  Delete "$DESKTOP\${APP}.lnk"
  Delete "$SMPROGRAMS\${APP}.lnk"
  DeleteRegKey HKCU "${ARP}"
  keepRegistration:
  Delete "$INSTDIR\Uninstall.exe"
  ; Leave config, data, logs and backups in place.
  RMDir "$INSTDIR"
SectionEnd
