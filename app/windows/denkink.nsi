; Installs Denkink for the person who starts this, without asking for an administrator. Made by windows/package.sh.
Target amd64-unicode
SetCompressor /SOLID lzma
!include MUI2.nsh
!include FileFunc.nsh

Name "Denkink"
OutFile "${OUT}"
; What takes the app away again is signed on its own, before it goes into the installer. See package.sh.
!ifdef KEEP
    !uninstfinalize 'cp "%1" "${KEEP}"' = 0
!endif
!ifdef TAKE
    !uninstfinalize 'cp "${TAKE}" "%1"' = 0
!endif
RequestExecutionLevel user
InstallDir "$LOCALAPPDATA\Programs\Denkink"
InstallDirRegKey HKCU "Software\Denkink" "Folder"
VIProductVersion "${VERSION}.0"
VIAddVersionKey "ProductName" "Denkink"
VIAddVersionKey "FileDescription" "Denkink Setup"
VIAddVersionKey "FileVersion" "${VERSION}"
VIAddVersionKey "ProductVersion" "${VERSION}"
VIAddVersionKey "LegalCopyright" "2026 deemkeen (botgarten), AGPL-3.0"

!define MUI_ICON "denkink.ico"
!define MUI_UNICON "denkink.ico"
!define MUI_FINISHPAGE_RUN "$INSTDIR\Denkink.exe"
!insertmacro MUI_PAGE_DIRECTORY
!insertmacro MUI_PAGE_INSTFILES
!insertmacro MUI_PAGE_FINISH
!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES
!insertmacro MUI_LANGUAGE "English"
!insertmacro MUI_LANGUAGE "German"

LangString OLD ${LANG_ENGLISH} "Denkink needs Windows 10, version 1809, or later."
LangString OLD ${LANG_GERMAN} "Denkink braucht Windows 10, Version 1809, oder neuer."
LangString RUNS ${LANG_ENGLISH} "Denkink is running. Close it, and then go on."
LangString RUNS ${LANG_GERMAN} "Denkink läuft gerade. Bitte erst beenden und dann fortfahren."
LangString DRAWING ${LANG_ENGLISH} "Denkink Drawing"
LangString DRAWING ${LANG_GERMAN} "Denkink-Zeichnung"
LangString INVITATION ${LANG_ENGLISH} "Denkink Invitation"
LangString INVITATION ${LANG_GERMAN} "Denkink-Einladung"

!define GONE "Software\Microsoft\Windows\CurrentVersion\Uninstall\Denkink"

Function .onInit
    ReadRegStr $0 HKLM "SOFTWARE\Microsoft\Windows NT\CurrentVersion" "CurrentBuildNumber"
    ${If} $0 < 17763
        MessageBox MB_ICONSTOP "$(OLD)" /SD IDOK
        Abort
    ${EndIf}
FunctionEnd

; A program that runs cannot be written to.
!macro WAIT un
Function ${un}WaitUntilClosed
    again:
    IfFileExists "$INSTDIR\Denkink.exe" 0 free
    ClearErrors
    FileOpen $0 "$INSTDIR\Denkink.exe" a
    IfErrors 0 closed
    MessageBox MB_RETRYCANCEL|MB_ICONEXCLAMATION "$(RUNS)" /SD IDCANCEL IDRETRY again
    Abort
    closed:
    FileClose $0
    free:
FunctionEnd
!macroend
!insertmacro WAIT ""
!insertmacro WAIT "un."

Section
    Call WaitUntilClosed
    SetOutPath "$INSTDIR"
    File "Denkink.exe"
    File "drawing.ico"
    File "licenses.txt"
    WriteUninstaller "$INSTDIR\Uninstall.exe"
    CreateShortcut "$SMPROGRAMS\Denkink.lnk" "$INSTDIR\Denkink.exe"
    WriteRegStr HKCU "Software\Denkink" "Folder" "$INSTDIR"

    WriteRegStr HKCU "Software\Classes\.strokes" "" "Denkink.Drawing"
    WriteRegStr HKCU "Software\Classes\.strokes" "Content Type" "application/vnd.denkink.drawing"
    WriteRegStr HKCU "Software\Classes\Denkink.Drawing" "" "$(DRAWING)"
    WriteRegStr HKCU "Software\Classes\Denkink.Drawing\DefaultIcon" "" "$INSTDIR\drawing.ico"
    WriteRegStr HKCU "Software\Classes\Denkink.Drawing\shell\open\command" "" '"$INSTDIR\Denkink.exe" "%1"'
    WriteRegStr HKCU "Software\Classes\.denkink" "" "Denkink.Invitation"
    WriteRegStr HKCU "Software\Classes\.denkink" "Content Type" "application/vnd.denkink.invitation"
    WriteRegStr HKCU "Software\Classes\Denkink.Invitation" "" "$(INVITATION)"
    WriteRegStr HKCU "Software\Classes\Denkink.Invitation\DefaultIcon" "" "$INSTDIR\Denkink.exe,0"
    WriteRegStr HKCU "Software\Classes\Denkink.Invitation\shell\open\command" "" '"$INSTDIR\Denkink.exe" "%1"'
    WriteRegStr HKCU "Software\Classes\denkink" "" "URL:Denkink"
    WriteRegStr HKCU "Software\Classes\denkink" "URL Protocol" ""
    WriteRegStr HKCU "Software\Classes\denkink\DefaultIcon" "" "$INSTDIR\Denkink.exe,0"
    WriteRegStr HKCU "Software\Classes\denkink\shell\open\command" "" '"$INSTDIR\Denkink.exe" "%1"'

    WriteRegStr HKCU "${GONE}" "DisplayName" "Denkink"
    WriteRegStr HKCU "${GONE}" "DisplayVersion" "${VERSION}"
    WriteRegStr HKCU "${GONE}" "DisplayIcon" "$INSTDIR\Denkink.exe,0"
    WriteRegStr HKCU "${GONE}" "Publisher" "deemkeen (botgarten)"
    WriteRegStr HKCU "${GONE}" "URLInfoAbout" "https://denkink.app"
    WriteRegStr HKCU "${GONE}" "InstallLocation" "$INSTDIR"
    WriteRegStr HKCU "${GONE}" "UninstallString" '"$INSTDIR\Uninstall.exe"'
    WriteRegStr HKCU "${GONE}" "QuietUninstallString" '"$INSTDIR\Uninstall.exe" /S'
    WriteRegDWORD HKCU "${GONE}" "NoModify" 1
    WriteRegDWORD HKCU "${GONE}" "NoRepair" 1
    ${GetSize} "$INSTDIR" "/S=0K" $0 $1 $2
    WriteRegDWORD HKCU "${GONE}" "EstimatedSize" $0
    ; Otherwise the Explorer goes on with old icons.
    System::Call 'shell32::SHChangeNotify(i 0x08000000, i 0, p 0, p 0)'
SectionEnd

; The drawings stay: they are in another folder.
Section "Uninstall"
    Call un.WaitUntilClosed
    Delete "$INSTDIR\Denkink.exe"
    Delete "$INSTDIR\drawing.ico"
    Delete "$INSTDIR\licenses.txt"
    Delete "$INSTDIR\Uninstall.exe"
    RMDir "$INSTDIR"
    Delete "$SMPROGRAMS\Denkink.lnk"
    DeleteRegKey HKCU "Software\Classes\Denkink.Drawing"
    DeleteRegKey HKCU "Software\Classes\Denkink.Invitation"
    DeleteRegKey HKCU "Software\Classes\denkink"
    ReadRegStr $0 HKCU "Software\Classes\.strokes" ""
    ${If} $0 == "Denkink.Drawing"
        DeleteRegKey HKCU "Software\Classes\.strokes"
    ${EndIf}
    ReadRegStr $0 HKCU "Software\Classes\.denkink" ""
    ${If} $0 == "Denkink.Invitation"
        DeleteRegKey HKCU "Software\Classes\.denkink"
    ${EndIf}
    DeleteRegKey HKCU "Software\Denkink"
    DeleteRegKey HKCU "${GONE}"
    System::Call 'shell32::SHChangeNotify(i 0x08000000, i 0, p 0, p 0)'
SectionEnd
