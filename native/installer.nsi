Unicode true
RequestExecutionLevel user
SetCompressor /SOLID lzma
!include MUI2.nsh
!include LogicLib.nsh
!include x64.nsh
!addplugindir "${PLUGINS}"
!define PRODUCT "uTools Lite"
!define VERSION "0.2.8"
!define EXE "uTools Lite.exe"
!define UNINST "Uninstall uTools Lite.exe"
!define KEY "Software\Microsoft\Windows\CurrentVersion\Uninstall\0c54780d-2307-5135-9b52-686244f27ce5"
!define MUI_ICON "target\package\icon.ico"
!define MUI_UNICON "target\package\icon.ico"
Name "uTools Lite 0.2.8"
OutFile "${OUTPUT}"
VIProductVersion "0.2.8.0"
VIAddVersionKey "ProductName" "uTools Lite"
VIAddVersionKey "FileDescription" "uTools Lite 安装程序"
VIAddVersionKey "FileVersion" "0.2.8"
VIAddVersionKey "LegalCopyright" "uTools Lite"
ShowInstDetails show
!insertmacro MUI_PAGE_WELCOME
!insertmacro MUI_PAGE_INSTFILES
!define MUI_FINISHPAGE_RUN "$INSTDIR\uTools Lite.exe"
!insertmacro MUI_PAGE_FINISH
!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES
!insertmacro MUI_LANGUAGE "SimpChinese"

Function .onInit
 SetShellVarContext current
 ${IfNot} ${RunningX64}
    Abort
 ${EndIf}
 !ifdef STAGING
 StrCpy $INSTDIR "$EXEDIR\isolated\uTools Lite"
 !else
 StrCpy $INSTDIR "$LOCALAPPDATA\Programs\uTools Lite"
 !endif
FunctionEnd
!macro CheckClosed
 !ifndef STAGING
 nsProcess::_FindProcess "uTools Lite.exe"
 Pop $0
 ${If} $0 == 0
    MessageBox MB_ICONSTOP "请从托盘退出 uTools Lite，再运行安装或卸载程序。" /SD IDOK
    SetErrorLevel 11
    Abort
 ${EndIf}
 !endif
!macroend
Section "uTools Lite"
 !insertmacro CheckClosed
 SetOutPath "$TEMP"
 StrCpy $R0 0
 IfFileExists "$INSTDIR\*.*" 0 fresh
 IfFileExists "$INSTDIR\uTools Lite.exe" 0 invalid
 IfFileExists "$INSTDIR\Uninstall uTools Lite.exe" 0 invalid
 System::Call 'kernel32::GetTickCount()i.r1'
 StrCpy $R1 "$INSTDIR.backup-$1"
 ClearErrors
 Rename "$INSTDIR" "$R1"
 IfErrors invalid
 StrCpy $R0 1
 fresh:
 ClearErrors
 SetOutPath "$INSTDIR"
 IfErrors failed
 File "target\package\uTools Lite.exe"
 IfErrors failed
 WriteUninstaller "$INSTDIR\Uninstall uTools Lite.exe"
 IfErrors failed
 !ifndef STAGING
 CreateShortCut "$DESKTOP\uTools Lite.lnk" "$INSTDIR\uTools Lite.exe"
 CreateShortCut "$SMPROGRAMS\uTools Lite.lnk" "$INSTDIR\uTools Lite.exe"
 WriteRegStr HKCU "${KEY}" "DisplayName" "uTools Lite 0.2.8"
 WriteRegStr HKCU "${KEY}" "DisplayVersion" "0.2.8"
 WriteRegStr HKCU "${KEY}" "Publisher" "uTools Lite"
 WriteRegStr HKCU "${KEY}" "InstallLocation" "$INSTDIR"
 WriteRegStr HKCU "${KEY}" "DisplayIcon" "$INSTDIR\uTools Lite.exe,0"
 WriteRegStr HKCU "${KEY}" "UninstallString" '$\"$INSTDIR\Uninstall uTools Lite.exe$\"'
 WriteRegStr HKCU "${KEY}" "QuietUninstallString" '$\"$INSTDIR\Uninstall uTools Lite.exe$\" /S'
 WriteRegDWORD HKCU "${KEY}" "EstimatedSize" 18500
 WriteRegDWORD HKCU "${KEY}" "NoModify" 1
 WriteRegDWORD HKCU "${KEY}" "NoRepair" 1
 ReadRegStr $1 HKCU "Software\Microsoft\Windows\CurrentVersion\Run" "electron.app.uTools Lite"
 ${If} $1 == "$INSTDIR\uTools Lite.exe"
 ${OrIf} $1 == '$\"$INSTDIR\uTools Lite.exe$\"'
    ClearErrors
    WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\Run" "UToolsNative" '$\"$INSTDIR\uTools Lite.exe$\"'
    IfErrors +2
    DeleteRegValue HKCU "Software\Microsoft\Windows\CurrentVersion\Run" "electron.app.uTools Lite"
 ${EndIf}
 !endif
 Goto done
 failed:
 SetOutPath "$TEMP"
 Delete "$INSTDIR\uTools Lite.exe"
 Delete "$INSTDIR\Uninstall uTools Lite.exe"
 RMDir "$INSTDIR"
 ${If} $R0 == 1
 Rename "$R1" "$INSTDIR"
 ${EndIf}
 invalid:
 MessageBox MB_ICONSTOP "无法安全更新目标目录。请检查程序是否已退出以及目录权限。" /SD IDOK
 SetErrorLevel 12
 Abort
 done:
SectionEnd
Section "Uninstall"
 !insertmacro CheckClosed
 SetShellVarContext current
 SetOutPath "$TEMP"
 !ifndef STAGING
 StrCmp $INSTDIR "$LOCALAPPDATA\Programs\uTools Lite" 0 skip
 Delete "$DESKTOP\uTools Lite.lnk"
 Delete "$SMPROGRAMS\uTools Lite.lnk"
 DeleteRegKey HKCU "${KEY}"
 DeleteRegValue HKCU "Software\Microsoft\Windows\CurrentVersion\Run" "UToolsNative"
 ReadRegStr $1 HKCU "Software\Microsoft\Windows\CurrentVersion\Run" "electron.app.uTools Lite"
 StrCmp $1 "$INSTDIR\uTools Lite.exe" 0 +2
 DeleteRegValue HKCU "Software\Microsoft\Windows\CurrentVersion\Run" "electron.app.uTools Lite"
 !endif
 Delete "$INSTDIR\uTools Lite.exe"
 Delete "$INSTDIR\Uninstall uTools Lite.exe"
 RMDir "$INSTDIR"
 !ifndef STAGING
 skip:
 !endif
SectionEnd
