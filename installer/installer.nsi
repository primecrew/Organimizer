; Organimizer Windows installer (NSIS 3, cross-built on Linux with makensis).
; Modelled on the Encode FFS installer (same layout, brand folder and modes).
; All identity values come from scripts/build-release.sh (-D...).
;
; - Per-user install by default (no administrator rights): %LOCALAPPDATA%\Programs\<APP_DIRNAME>
; - Optional "for everyone" (Program Files; asks for administrator rights)
; - Start Menu shortcut under <PUBLISHER>\<APP_NAME> (default on), desktop shortcut (optional)
; - Listed in Add/Remove Programs (HKCU or HKLM ...\Uninstall\<APP_ID>)
; - A later setup finds that entry and upgrades in place (same folder and mode, who/where
;   pages skipped); old shortcuts are replaced, never duplicated. If the app is running,
;   setup asks you to close it first.
; - 3.0 rename: an installed PhotoSorter (2.x, <LEGACY_ID> uninstall entry) counts as an
;   upgrade. The banner reads "Updating existing installation: PhotoSorter v2.0.5 →
;   Organimizer v3.0.7"; Organimizer goes next to it (...\PhotoSorter →
;   ...\Organimizer, same mode). After the new files are in place setup removes only
;   PhotoSorter's own program files, its Start Menu / desktop shortcuts and its Add/Remove
;   entry. PhotoSorter.ini, presets, undo logs and photos are never deleted; the app imports
;   the old settings on first start and leaves the old file as it is.
; - 3.0.2 display name: 3.0.0/3.0.1 used the visible name "PrimeCrew Organimizer"
;   (<PREV_APP_NAME>). Same install folder, same Add/Remove key (<APP_ID>), same settings
;   path. Setup writes <PUBLISHER>\<APP_NAME>.lnk and deletes leftover
;   <PUBLISHER>\<PREV_APP_NAME>.lnk (and the same name at the Start Menu root and on the
;   desktop) so the shortcut and Add/Remove entry are not duplicated.
; - Shared PrimeCrew setup look (same on every PrimeCrew installer):
;     upgrade: first page and Ready page start with the banner
;              "Updating existing installation: <App> v<old> → v<new>", then
;              "Installed in: <path>" as read-only text (no Browse; the folder never moves)
;     fresh:   title "New installation"; the folder page is labelled "Install to:" (editable,
;              Browse); the Ready page repeats "New installation" / "Install to: <path>"
;     finish:  "Updated to v<new> in <path>"  or  "Installed v<new> to <path>"
; - Writes <MARKER> next to the exe so the app keeps <INI_NAME> in
;   %APPDATA%\<PUBLISHER>\<APP_SHORT> (Program Files is not writable)
; - Uninstall removes only the files setup installed and the shortcuts; the brand Start Menu
;   folder only if it is empty (other PrimeCrew apps keep theirs). Settings, presets, undo logs
;   and your files are never deleted.
; Silent: setup.exe /S [/ALLUSERS] [/DESKTOP] [/D=path]   uninstall.exe /S [/ALLUSERS]

Unicode true
Target amd64-unicode
!ifndef APP_NAME
  !error "Build with scripts/build-release.sh"
!endif
!ifndef PUBLISHER
  !error "Build with scripts/build-release.sh (PUBLISHER is required)"
!endif
!ifndef LEGACY_ID
  !error "Build with scripts/build-release.sh (LEGACY_* values are required)"
!endif
!ifndef PREV_APP_NAME
  !error "Build with scripts/build-release.sh (PREV_APP_NAME is required)"
!endif
!ifndef DOCS_DIR
  !error "DOCS_DIR (the rendered user guide, scripts/docs_to_html.py) is required"
!endif
!define SETTINGS_DIR "%APPDATA%\${PUBLISHER}\${APP_SHORT}"
; The guide's own files only (html pages and their images); anything else in docs\ stays.
!macro RemoveGuide
  Delete "$INSTDIR\docs\images\*.png"
  RMDir "$INSTDIR\docs\images"
  Delete "$INSTDIR\docs\*.html"
  RMDir "$INSTDIR\docs"
!macroend

!include "MUI2.nsh"
!include "LogicLib.nsh"
!include "FileFunc.nsh"
!include "nsDialogs.nsh"
!include "x64.nsh"
!include "Sections.nsh"

Name "${APP_NAME}"
OutFile "${OUTFILE}"
RequestExecutionLevel user
SetCompressor /SOLID lzma
BrandingText "${PUBLISHER}"
ShowInstDetails show
ShowUninstDetails show

VIProductVersion "${VERSION4}"
VIAddVersionKey "ProductName" "${APP_NAME}"
VIAddVersionKey "CompanyName" "${PUBLISHER}"
VIAddVersionKey "FileDescription" "${APP_NAME} setup"
VIAddVersionKey "FileVersion" "${APP_VERSION}"
VIAddVersionKey "ProductVersion" "${APP_VERSION}"
VIAddVersionKey "LegalCopyright" "Copyright (C) 2026 ${PUBLISHER}. GPL v3 or later."

!define UNINST_KEY "Software\Microsoft\Windows\CurrentVersion\Uninstall\${APP_ID}"
!define LEGACY_KEY "Software\Microsoft\Windows\CurrentVersion\Uninstall\${LEGACY_ID}"

Var AllUsers        ; 1 = for everyone (HKLM, Program Files)
Var RadioMe
Var RadioAll
Var WantDesktop     ; 1 = desktop shortcut (silent /DESKTOP)
Var Upgrade         ; 1 = existing install found
Var InstalledVersion
Var WelcomeMsg
Var WelcomeTitle
Var FinishTitle
Var FinishMsg
Var Banner          ; "Updating existing installation: ..." or "New installation"
Var PathLabel       ; "Installed in:" or "Install to:"
Var BannerFont
Var Legacy          ; 1 = the existing install is the old ${LEGACY_NAME}
Var LegacyDir       ; its folder

!define MUI_ICON "${ICON}"
!define MUI_UNICON "${ICON}"
!define MUI_ABORTWARNING
!define MUI_COMPONENTSPAGE_SMALLDESC
!define ABOUT_TEXT "${APP_NAME} renames and sorts files into date folders and organizes movies and TV shows for Plex. It always shows a preview first, never overwrites or deletes files, and every run can be undone."
; Title and text are set at run time (.onInit / FinishPre): upgrade banner or "New installation"
!define MUI_WELCOMEPAGE_TITLE "$WelcomeTitle"
!define MUI_WELCOMEPAGE_TITLE_3LINES
!define MUI_WELCOMEPAGE_TEXT "$WelcomeMsg"
!define MUI_FINISHPAGE_TITLE "$FinishTitle"
!define MUI_FINISHPAGE_TEXT "$FinishMsg"
!define MUI_FINISHPAGE_RUN "$INSTDIR\${APP_EXE}"
!define MUI_FINISHPAGE_RUN_TEXT "Start ${APP_NAME} now"

!insertmacro MUI_PAGE_WELCOME
Page custom InstallModePage InstallModeLeave
!define MUI_PAGE_HEADER_TEXT "New installation"
!define MUI_PAGE_HEADER_SUBTEXT "Choose where to install ${APP_NAME} v${APP_VERSION}."
!define MUI_DIRECTORYPAGE_TEXT_TOP "Setup will install ${APP_NAME} in the folder below. To use another folder, click Browse."
!define MUI_DIRECTORYPAGE_TEXT_DESTINATION "Install to:"
!define MUI_PAGE_CUSTOMFUNCTION_PRE DirectoryPagePre
!insertmacro MUI_PAGE_DIRECTORY
!insertmacro MUI_PAGE_COMPONENTS
Page custom ReadyPage
!insertmacro MUI_PAGE_INSTFILES
!define MUI_PAGE_CUSTOMFUNCTION_PRE FinishPre
!insertmacro MUI_PAGE_FINISH

!define MUI_UNCONFIRMPAGE_TEXT_TOP "${APP_NAME} will be removed from the folder below. Your files, undo logs, settings and presets (${SETTINGS_DIR}) are not touched."
!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES

!insertmacro MUI_LANGUAGE "English"

; ------------------------------------------------------------------ helpers

Function TrimDir
  ; In/out: $0 - drop a trailing backslash
  Push $1
  Push $2
  StrLen $1 $0
  ${If} $1 > 0
    IntOp $1 $1 - 1
    StrCpy $2 $0 1 $1
    ${If} $2 == "\"
      StrCpy $0 $0 $1
    ${EndIf}
  ${EndIf}
  Pop $2
  Pop $1
FunctionEnd

Function DetectExistingInstall
  ; HKCU first (unless /ALLUSERS), then HKLM; the folder must still contain ${APP_EXE}.
  ${If} $AllUsers != 1
    ClearErrors
    ReadRegStr $0 HKCU "${UNINST_KEY}" "InstallLocation"
    ${If} $0 != ""
      Call TrimDir
      ${If} ${FileExists} "$0\${APP_EXE}"
        ReadRegStr $1 HKCU "${UNINST_KEY}" "DisplayVersion"
        StrCpy $INSTDIR $0
        StrCpy $InstalledVersion $1
        StrCpy $AllUsers 0
        StrCpy $Upgrade 1
        Return
      ${EndIf}
    ${EndIf}
  ${EndIf}
  ClearErrors
  ReadRegStr $0 HKLM "${UNINST_KEY}" "InstallLocation"
  ${If} $0 != ""
    Call TrimDir
    ${If} ${FileExists} "$0\${APP_EXE}"
      ReadRegStr $1 HKLM "${UNINST_KEY}" "DisplayVersion"
      StrCpy $INSTDIR $0
      StrCpy $InstalledVersion $1
      StrCpy $AllUsers 1
      StrCpy $Upgrade 1
      Return
    ${EndIf}
  ${EndIf}
  Call DetectLegacyInstall
FunctionEnd

Function DetectLegacyInstall
  ; The old ${LEGACY_NAME} (2.x): same order (HKCU unless /ALLUSERS, then HKLM).
  ${If} $AllUsers != 1
    ClearErrors
    ReadRegStr $0 HKCU "${LEGACY_KEY}" "InstallLocation"
    ${If} $0 != ""
      Call TrimDir
      ${If} ${FileExists} "$0\${LEGACY_EXE}"
        ReadRegStr $InstalledVersion HKCU "${LEGACY_KEY}" "DisplayVersion"
        StrCpy $AllUsers 0
        Goto DetectLegacy_Found
      ${EndIf}
    ${EndIf}
  ${EndIf}
  ClearErrors
  ReadRegStr $0 HKLM "${LEGACY_KEY}" "InstallLocation"
  ${If} $0 != ""
    Call TrimDir
    ${If} ${FileExists} "$0\${LEGACY_EXE}"
      ReadRegStr $InstalledVersion HKLM "${LEGACY_KEY}" "DisplayVersion"
      StrCpy $AllUsers 1
      Goto DetectLegacy_Found
    ${EndIf}
  ${EndIf}
  Return
  DetectLegacy_Found:
  StrCpy $LegacyDir $0
  StrCpy $Legacy 1
  StrCpy $Upgrade 1
  ; ...\PhotoSorter -> ...\Organimizer (same parent); a folder with another name is reused
  ${GetFileName} $0 $1
  ${GetParent} $0 $2
  ${If} $1 == "${LEGACY_DIRNAME}"
  ${AndIf} $2 != ""
    StrCpy $INSTDIR "$2\${APP_DIRNAME}"
  ${Else}
    StrCpy $INSTDIR $0
  ${EndIf}
FunctionEnd

Function SetModeTexts
  ; Shared PrimeCrew look. $INSTDIR is final on an upgrade (it never moves).
  ${If} $Upgrade == 1
  ${AndIf} $Legacy == 1
    ${If} $InstalledVersion == ""
      StrCpy $Banner "Updating existing installation: ${LEGACY_NAME} → ${APP_NAME} v${APP_VERSION}"
    ${Else}
      StrCpy $Banner "Updating existing installation: ${LEGACY_NAME} v$InstalledVersion → ${APP_NAME} v${APP_VERSION}"
    ${EndIf}
    StrCpy $PathLabel "Installs to:"
    StrCpy $WelcomeTitle "$Banner"
    ${If} $AllUsers == 1
      StrCpy $1 "for everyone on this PC"
    ${Else}
      StrCpy $1 "just for you"
    ${EndIf}
    StrCpy $WelcomeMsg "${LEGACY_NAME} is now ${APP_NAME}.$\r$\n$\r$\n$PathLabel$\r$\n$INSTDIR$\r$\n($1)$\r$\n$\r$\nAfterwards setup removes the old ${LEGACY_NAME} program from $LegacyDir with its shortcut and Add/Remove entry. Your settings and presets are taken over on first start (the old ${LEGACY_INI} is kept); your files and undo logs are not touched."
  ${ElseIf} $Upgrade == 1
    ${If} $InstalledVersion == ""
      StrCpy $Banner "Updating existing installation: ${APP_NAME} (version unknown) → v${APP_VERSION}"
    ${Else}
      StrCpy $Banner "Updating existing installation: ${APP_NAME} v$InstalledVersion → v${APP_VERSION}"
    ${EndIf}
    StrCpy $PathLabel "Installed in:"
    StrCpy $WelcomeTitle "$Banner"
    ${If} $AllUsers == 1
      StrCpy $1 "for everyone on this PC"
    ${Else}
      StrCpy $1 "just for you"
    ${EndIf}
    StrCpy $WelcomeMsg "$PathLabel$\r$\n$INSTDIR$\r$\n$\r$\nThe update stays in this folder ($1). Your settings, presets and undo logs are kept, and your files are not touched.$\r$\n$\r$\n${ABOUT_TEXT}"
  ${Else}
    StrCpy $Banner "New installation"
    StrCpy $PathLabel "Install to:"
    StrCpy $WelcomeTitle "New installation"
    StrCpy $WelcomeMsg "This installs ${APP_NAME} v${APP_VERSION} by ${PUBLISHER}.$\r$\n$\r$\n${ABOUT_TEXT}$\r$\n$\r$\nYou can choose who gets it and where it goes on the next pages. Settings and presets are kept in ${SETTINGS_DIR}."
  ${EndIf}
FunctionEnd


Function DirectoryPagePre
  ${If} $Upgrade == 1
    Abort
  ${EndIf}
FunctionEnd

Function ExeIsInUse
  ; 1 if an app window is open (winit's window class + the app title; an Explorer window on
  ; a folder with that name has another class), or the installed exe (or the old
  ; ${LEGACY_EXE} being replaced) cannot be opened exclusively (it is running)
  FindWindow $0 "Window Class" "${APP_NAME}"
  ${If} $0 != 0
    Push 1
    Return
  ${EndIf}
  ; 3.0.0/3.0.1 window title was ${PREV_APP_NAME}
  FindWindow $0 "Window Class" "${PREV_APP_NAME}"
  ${If} $0 != 0
    Push 1
    Return
  ${EndIf}
  ${If} $Legacy == 1
    FindWindow $0 "Window Class" "${LEGACY_NAME}"
    ${If} $0 != 0
      Push 1
      Return
    ${EndIf}
    System::Call 'kernel32::CreateFileW(w "$LegacyDir\${LEGACY_EXE}", i 0x80000000, i 0, p 0, i 3, i 0, p 0) p .r0'
    StrCmp $0 "-1" ExeIsInUse_Yes
    StrCmp $0 "0xFFFFFFFF" ExeIsInUse_Yes
    StrCmp $0 "0xFFFFFFFFFFFFFFFF" ExeIsInUse_Yes
    System::Call 'kernel32::CloseHandle(p r0)'
  ${EndIf}
  ${IfNot} ${FileExists} "$INSTDIR\${APP_EXE}"
    Push 0
    Return
  ${EndIf}
  System::Call 'kernel32::CreateFileW(w "$INSTDIR\${APP_EXE}", i 0x80000000, i 0, p 0, i 3, i 0, p 0) p .r0'
  StrCmp $0 "-1" ExeIsInUse_Yes
  StrCmp $0 "0xFFFFFFFF" ExeIsInUse_Yes
  StrCmp $0 "0xFFFFFFFFFFFFFFFF" ExeIsInUse_Yes
  System::Call 'kernel32::CloseHandle(p r0)'
  Push 0
  Return
  ExeIsInUse_Yes:
  Push 1
FunctionEnd

Function CheckAppNotRunning
  StrCpy $R9 0
  CheckAppNotRunning_Retry:
  Call ExeIsInUse
  Pop $0
  ${If} $0 == 0
    Return
  ${EndIf}
  ${If} ${Silent}
    ; In-place updater starts this setup then exits. Wait up to ~30s for the
    ; running exe to unlock instead of aborting immediately.
    IntOp $R9 $R9 + 1
    ${If} $R9 > 30
      SetErrorLevel 1618
      Abort "${APP_NAME} (or ${LEGACY_NAME}) is running. Close it and run setup again."
    ${EndIf}
    Sleep 1000
    Goto CheckAppNotRunning_Retry
  ${EndIf}
  MessageBox MB_RETRYCANCEL|MB_ICONEXCLAMATION "${APP_NAME} (or ${LEGACY_NAME}) is running.$\r$\n$\r$\nPlease close it and click Retry to continue, or Cancel to stop setup." IDRETRY CheckAppNotRunning_Retry
  Abort
FunctionEnd

!macro SetMode
  ${If} $AllUsers == 1
    SetShellVarContext all
  ${Else}
    SetShellVarContext current
  ${EndIf}
!macroend

Function IsAdmin
  UserInfo::GetAccountType
  Pop $0
  ${If} $0 == "Admin"
    Push 1
  ${Else}
    Push 0
  ${EndIf}
FunctionEnd

Function DefaultDir
  ${If} $AllUsers == 1
    ${If} ${RunningX64}
      StrCpy $INSTDIR "$PROGRAMFILES64\${APP_DIRNAME}"
    ${Else}
      StrCpy $INSTDIR "$PROGRAMFILES\${APP_DIRNAME}"
    ${EndIf}
  ${Else}
    StrCpy $INSTDIR "$LOCALAPPDATA\Programs\${APP_DIRNAME}"
  ${EndIf}
FunctionEnd

Function InstallModePage
  ${If} $Upgrade == 1
  ${OrIf} $AllUsers == 1
    Abort
  ${EndIf}
  !insertmacro MUI_HEADER_TEXT "Who should get ${APP_NAME}?" "Choose whether to install it just for you or for everyone on this PC."
  nsDialogs::Create 1018
  Pop $0
  ${NSD_CreateRadioButton} 0 10u 100% 12u "&Just for me (recommended – no administrator rights needed)"
  Pop $RadioMe
  ${NSD_CreateLabel} 12u 24u 95% 20u "Installs to $LOCALAPPDATA\Programs\${APP_DIRNAME}."
  Pop $0
  ${NSD_CreateRadioButton} 0 50u 100% 12u "For &everyone on this PC (needs administrator rights)"
  Pop $RadioAll
  ${NSD_CreateLabel} 12u 64u 95% 20u "Installs to Program Files. Windows will ask for permission."
  Pop $0
  ${NSD_Check} $RadioMe
  nsDialogs::Show
FunctionEnd

Function InstallModeLeave
  ${NSD_GetState} $RadioAll $0
  ${If} $0 == ${BST_CHECKED}
    Call IsAdmin
    Pop $1
    ${If} $1 != 1
      ExecShell "runas" "$EXEPATH" "/ALLUSERS"
      Quit
    ${EndIf}
    StrCpy $AllUsers 1
  ${Else}
    StrCpy $AllUsers 0
  ${EndIf}
  Call DefaultDir
FunctionEnd

; ------------------------------------------------------------------ sections
Section "${APP_NAME} (required)" SecApp
  SectionIn RO
  !insertmacro SetMode
  Call CheckAppNotRunning
  SetOutPath "$INSTDIR"
  File "/oname=${APP_EXE}" "${EXE_PATH}"
  File "/oname=README.txt" "${DOC_DIR}\README.txt"
  File "/oname=LICENSE" "${SRC_DIR}\LICENSE"
  File "/oname=COPYRIGHT" "${SRC_DIR}\COPYRIGHT"
  File "/oname=THIRD-PARTY-NOTICES.txt" "${DOC_DIR}\THIRD-PARTY-NOTICES.txt"
  ; leftover from 3.0.0–3.0.7; the user guide is now docs\index.html
  Delete "$INSTDIR\HELP.md"
  ; offline user guide (Help › User Guide opens docs\index.html); pages from an older version are replaced
  !insertmacro RemoveGuide
  SetOutPath "$INSTDIR\docs"
  File "${DOCS_DIR}\*.html"
  SetOutPath "$INSTDIR\docs\images"
  File "${DOCS_DIR}\images\*.png"
  SetOutPath "$INSTDIR"
  ; tells the app it is installed: settings go to %APPDATA%, not next to the exe
  FileOpen $0 "$INSTDIR\${MARKER}" w
  FileWrite $0 "Installed by setup. ${APP_NAME} keeps ${INI_NAME} (settings, presets, window layout) in ${SETTINGS_DIR}.$\r$\n"
  FileClose $0
  WriteUninstaller "$INSTDIR\uninstall.exe"

  ${If} $AllUsers == 1
    StrCpy $2 "/ALLUSERS"
  ${Else}
    StrCpy $2 "/CURRENTUSER"
  ${EndIf}
  ${GetSize} "$INSTDIR" "/S=0K" $3 $4 $5
  IntFmt $3 "0x%08X" $3
  ${If} $AllUsers == 1
    WriteRegStr HKLM "${UNINST_KEY}" "DisplayName" "${APP_NAME}"
    WriteRegStr HKLM "${UNINST_KEY}" "DisplayVersion" "${APP_VERSION}"
    WriteRegStr HKLM "${UNINST_KEY}" "Publisher" "${PUBLISHER}"
    WriteRegStr HKLM "${UNINST_KEY}" "DisplayIcon" "$INSTDIR\${APP_EXE},0"
    WriteRegStr HKLM "${UNINST_KEY}" "InstallLocation" "$INSTDIR"
    WriteRegStr HKLM "${UNINST_KEY}" "UninstallString" '"$INSTDIR\uninstall.exe" $2'
    WriteRegStr HKLM "${UNINST_KEY}" "QuietUninstallString" '"$INSTDIR\uninstall.exe" $2 /S'
    WriteRegDWORD HKLM "${UNINST_KEY}" "NoModify" 1
    WriteRegDWORD HKLM "${UNINST_KEY}" "NoRepair" 1
    WriteRegDWORD HKLM "${UNINST_KEY}" "EstimatedSize" $3
  ${Else}
    WriteRegStr HKCU "${UNINST_KEY}" "DisplayName" "${APP_NAME}"
    WriteRegStr HKCU "${UNINST_KEY}" "DisplayVersion" "${APP_VERSION}"
    WriteRegStr HKCU "${UNINST_KEY}" "Publisher" "${PUBLISHER}"
    WriteRegStr HKCU "${UNINST_KEY}" "DisplayIcon" "$INSTDIR\${APP_EXE},0"
    WriteRegStr HKCU "${UNINST_KEY}" "InstallLocation" "$INSTDIR"
    WriteRegStr HKCU "${UNINST_KEY}" "UninstallString" '"$INSTDIR\uninstall.exe" $2'
    WriteRegStr HKCU "${UNINST_KEY}" "QuietUninstallString" '"$INSTDIR\uninstall.exe" $2 /S'
    WriteRegDWORD HKCU "${UNINST_KEY}" "NoModify" 1
    WriteRegDWORD HKCU "${UNINST_KEY}" "NoRepair" 1
    WriteRegDWORD HKCU "${UNINST_KEY}" "EstimatedSize" $3
  ${EndIf}
  ${If} $Legacy == 1
    Call RemoveLegacy
  ${EndIf}
SectionEnd

Function RemoveLegacy
  ; The new program is in place: remove what the ${LEGACY_NAME} setup installed (its files,
  ; shortcuts and Add/Remove entry). Never its settings, presets, undo logs or your files.
  DetailPrint "Removing the old ${LEGACY_NAME} program from $LegacyDir"
  Delete "$LegacyDir\${LEGACY_EXE}"
  Delete "$LegacyDir\${LEGACY_MARKER}"
  ${If} $LegacyDir != $INSTDIR
    Delete "$LegacyDir\README.txt"
    Delete "$LegacyDir\HELP.md"
    Delete "$LegacyDir\LICENSE"
    Delete "$LegacyDir\COPYRIGHT"
    Delete "$LegacyDir\THIRD-PARTY-NOTICES.txt"
    Delete "$LegacyDir\uninstall.exe"
    RMDir "$LegacyDir" ; only if empty: anything else there stays
  ${EndIf}
  Delete "$SMPROGRAMS\${PUBLISHER}\${LEGACY_NAME}.lnk"
  Delete "$SMPROGRAMS\${LEGACY_NAME}.lnk"
  Delete "$DESKTOP\${LEGACY_NAME}.lnk"
  ${If} $AllUsers == 1
    DeleteRegKey HKLM "${LEGACY_KEY}"
  ${Else}
    DeleteRegKey HKCU "${LEGACY_KEY}"
  ${EndIf}
FunctionEnd

Section "Start Menu shortcut" SecStart
  !insertmacro SetMode
  ; Grouped with the other PrimeCrew Software titles (same brand folder as Encode FFS).
  ; Replaced on every install, so an upgrade never leaves a duplicate.
  CreateDirectory "$SMPROGRAMS\${PUBLISHER}"
  Delete "$SMPROGRAMS\${PUBLISHER}\${APP_NAME}.lnk"
  CreateShortcut "$SMPROGRAMS\${PUBLISHER}\${APP_NAME}.lnk" "$INSTDIR\${APP_EXE}" "" "$INSTDIR\${APP_EXE}" 0
  ; leftover visible name from 3.0.0/3.0.1, and a root-level shortcut, would be duplicates
  Delete "$SMPROGRAMS\${PUBLISHER}\${PREV_APP_NAME}.lnk"
  Delete "$SMPROGRAMS\${PREV_APP_NAME}.lnk"
  Delete "$SMPROGRAMS\${APP_NAME}.lnk"
SectionEnd

Section /o "Desktop shortcut" SecDesktop
  !insertmacro SetMode
  Delete "$DESKTOP\${APP_NAME}.lnk"
  Delete "$DESKTOP\${PREV_APP_NAME}.lnk"
  CreateShortcut "$DESKTOP\${APP_NAME}.lnk" "$INSTDIR\${APP_EXE}" "" "$INSTDIR\${APP_EXE}" 0
SectionEnd

; ------------------------------------------------------------------ Ready / Finish pages
; (after the sections: they read ${SecStart} / ${SecDesktop})
Function ReadyPage
  ; "Ready to Install": banner + read-only path (label text, no Browse), then a short summary
  Call SetModeTexts ; $INSTDIR may have changed on the folder page (fresh install)
  !insertmacro MUI_HEADER_TEXT "Ready to install" "Check the details below, then click Install."
  nsDialogs::Create 1018
  Pop $0
  ${If} $0 == error
    Abort
  ${EndIf}
  ${If} $Legacy == 1
    ; "PhotoSorter v2.0.5 → Organimizer v3.0.7" / previous-name banners: two lines
    CreateFont $BannerFont "$(^Font)" 9 700
    ${NSD_CreateLabel} 0 0 100% 26u "$Banner"
    Pop $1
  ${Else}
    CreateFont $BannerFont "$(^Font)" 10 700
    ${NSD_CreateLabel} 0 0 100% 22u "  $Banner"
    Pop $1
    ${NSD_AddStyle} $1 ${SS_CENTERIMAGE} ; one line, vertically centred in the coloured band
  ${EndIf}
  SendMessage $1 ${WM_SETFONT} $BannerFont 1
  ${If} $Upgrade == 1
    SetCtlColors $1 0x000000 0xFFF2CC ; pale amber: updating
  ${Else}
    SetCtlColors $1 0x000000 0xDDEBF7 ; pale blue: new
  ${EndIf}
  ${If} $Legacy == 1
    StrCpy $4 4 ; the two-line banner pushes everything down a little
  ${Else}
    StrCpy $4 0
  ${EndIf}
  IntOp $5 30 + $4
  ${NSD_CreateLabel} 0 $5u 100% 10u "$PathLabel"
  Pop $1
  IntOp $5 41 + $4
  ${NSD_CreateLabel} 8u $5u 97% 20u "$INSTDIR"
  Pop $1
  ${If} $AllUsers == 1
    StrCpy $2 "Everyone on this PC (Program Files)"
  ${Else}
    StrCpy $2 "Just you (no administrator rights)"
  ${EndIf}
  StrCpy $3 "Start Menu: "
  ${If} ${SectionIsSelected} ${SecStart}
    StrCpy $3 "$3${PUBLISHER}\${APP_NAME}"
  ${Else}
    StrCpy $3 "$3no shortcut"
  ${EndIf}
  ${If} ${SectionIsSelected} ${SecDesktop}
    StrCpy $3 "$3$\r$\nDesktop: shortcut"
  ${Else}
    StrCpy $3 "$3$\r$\nDesktop: no shortcut"
  ${EndIf}
  ${NSD_CreateLabel} 0 66u 100% 38u "Installed for: $2$\r$\n$3$\r$\nSettings and presets: ${SETTINGS_DIR}"
  Pop $1
  ${If} $Legacy == 1
    ${NSD_CreateLabel} 0 104u 100% 34u "Click Install to update. Then the old ${LEGACY_NAME} program, its shortcut and its Add/Remove entry are removed from $LegacyDir. Your settings, presets, undo logs and files are kept."
  ${ElseIf} $Upgrade == 1
    ${NSD_CreateLabel} 0 110u 100% 24u "Click Install to update. Your settings, presets, undo logs and files are kept."
  ${Else}
    ${NSD_CreateLabel} 0 110u 100% 24u "Click Install to start."
  ${EndIf}
  Pop $1
  GetDlgItem $1 $HWNDPARENT 1
  SendMessage $1 ${WM_SETTEXT} 0 "STR:$(^InstallBtn)"
  nsDialogs::Show
FunctionEnd

Function FinishPre
  ${If} $Legacy == 1
    StrCpy $FinishTitle "${APP_NAME} is installed"
    StrCpy $FinishMsg "Updated from ${LEGACY_NAME} v$InstalledVersion to v${APP_VERSION} in $INSTDIR$\r$\n$\r$\nOld ${LEGACY_NAME} removed; settings follow on first start."
  ${ElseIf} $Upgrade == 1
    StrCpy $FinishTitle "${APP_NAME} is up to date"
    StrCpy $FinishMsg "Updated to v${APP_VERSION} in $INSTDIR$\r$\n$\r$\nYour settings, presets and undo logs were kept."
  ${Else}
    StrCpy $FinishTitle "${APP_NAME} is installed"
    StrCpy $FinishMsg "Installed v${APP_VERSION} to $INSTDIR$\r$\n$\r$\nFind it in the Start Menu under ${PUBLISHER}."
  ${EndIf}
FunctionEnd

Function .onInstSuccess
  ; Silent setup has no finish page; relaunch so an in-place update comes back up.
  ${If} ${Silent}
    Exec "$INSTDIR\${APP_EXE}"
  ${EndIf}
FunctionEnd

Function .onInit
  StrCpy $AllUsers 0
  StrCpy $WantDesktop 0
  StrCpy $Upgrade 0
  StrCpy $Legacy 0
  StrCpy $LegacyDir ""
  StrCpy $InstalledVersion ""
  StrCpy $WelcomeMsg ""
  ${GetParameters} $R0
  ClearErrors
  ${GetOptions} $R0 "/ALLUSERS" $R1
  ${IfNot} ${Errors}
    StrCpy $AllUsers 1
  ${EndIf}
  ClearErrors
  ${GetOptions} $R0 "/DESKTOP" $R1
  ${IfNot} ${Errors}
    StrCpy $WantDesktop 1
  ${EndIf}
  ${If} $INSTDIR == ""
    Call DetectExistingInstall
  ${EndIf}
  ${If} $AllUsers == 1
    Call IsAdmin
    Pop $0
    ${If} $0 != 1
      ${If} ${Silent}
        SetErrorLevel 740
        Quit
      ${EndIf}
      ExecShell "runas" "$EXEPATH" "/ALLUSERS"
      Quit
    ${EndIf}
  ${EndIf}
  ${If} $INSTDIR == ""
    Call DefaultDir
  ${EndIf}
  ; /D=path (in-place updater) skips DetectExistingInstall; still treat an
  ; existing copy in that folder as an upgrade (do not reset shortcuts / data).
  ${If} $Upgrade == 0
    ${If} ${FileExists} "$INSTDIR\${APP_EXE}"
    ${OrIf} ${FileExists} "$INSTDIR\Organimizer.installed"
      StrCpy $Upgrade 1
    ${EndIf}
  ${EndIf}
  Call SetModeTexts
  ${If} $Upgrade == 1
    ; keep the desktop shortcut on upgrade if there is one
    !insertmacro SetMode
    ${If} ${FileExists} "$DESKTOP\${APP_NAME}.lnk"
      StrCpy $WantDesktop 1
    ${EndIf}
    ${If} ${FileExists} "$DESKTOP\${PREV_APP_NAME}.lnk"
      StrCpy $WantDesktop 1
    ${EndIf}
    ${If} $Legacy == 1
    ${AndIf} ${FileExists} "$DESKTOP\${LEGACY_NAME}.lnk"
      StrCpy $WantDesktop 1
    ${EndIf}
  ${EndIf}
  ${If} $WantDesktop == 1
    SectionGetFlags ${SecDesktop} $0
    IntOp $0 $0 | ${SF_SELECTED}
    SectionSetFlags ${SecDesktop} $0
  ${EndIf}
FunctionEnd

!insertmacro MUI_FUNCTION_DESCRIPTION_BEGIN
  !insertmacro MUI_DESCRIPTION_TEXT ${SecApp} "The program, README, HELP, LICENSE (GPL v3), COPYRIGHT and third-party notices."
  !insertmacro MUI_DESCRIPTION_TEXT ${SecStart} "A shortcut in the Start Menu, under ${PUBLISHER}."
  !insertmacro MUI_DESCRIPTION_TEXT ${SecDesktop} "A shortcut on the desktop."
!insertmacro MUI_FUNCTION_DESCRIPTION_END

; ------------------------------------------------------------------ uninstaller
Function un.IsAdmin
  UserInfo::GetAccountType
  Pop $0
  ${If} $0 == "Admin"
    Push 1
  ${Else}
    Push 0
  ${EndIf}
FunctionEnd

Section "un.${APP_NAME}" UnSecApp
  SectionIn RO
  !insertmacro SetMode
  Delete "$SMPROGRAMS\${PUBLISHER}\${APP_NAME}.lnk"
  Delete "$SMPROGRAMS\${PUBLISHER}\${PREV_APP_NAME}.lnk"
  RMDir "$SMPROGRAMS\${PUBLISHER}" ; only if empty: other PrimeCrew apps keep the folder
  Delete "$SMPROGRAMS\${APP_NAME}.lnk"
  Delete "$SMPROGRAMS\${PREV_APP_NAME}.lnk"
  Delete "$DESKTOP\${APP_NAME}.lnk"
  Delete "$DESKTOP\${PREV_APP_NAME}.lnk"
  ; only the files setup installed (never settings, presets, undo logs or your files)
  Delete "$INSTDIR\${APP_EXE}"
  Delete "$INSTDIR\README.txt"
  Delete "$INSTDIR\HELP.md"
  !insertmacro RemoveGuide
  Delete "$INSTDIR\LICENSE"
  Delete "$INSTDIR\COPYRIGHT"
  Delete "$INSTDIR\THIRD-PARTY-NOTICES.txt"
  Delete "$INSTDIR\${MARKER}"
  Delete "$INSTDIR\uninstall.exe"
  RMDir "$INSTDIR" ; only if empty: anything else you put there stays
  ${If} $AllUsers == 1
    DeleteRegKey HKLM "${UNINST_KEY}"
  ${Else}
    DeleteRegKey HKCU "${UNINST_KEY}"
  ${EndIf}
SectionEnd

Function un.onInit
  StrCpy $AllUsers 0
  ${GetParameters} $R0
  ClearErrors
  ${GetOptions} $R0 "/ALLUSERS" $R1
  ${IfNot} ${Errors}
    StrCpy $AllUsers 1
    Call un.IsAdmin
    Pop $0
    ${If} $0 != 1
      ${If} ${Silent}
        SetErrorLevel 740
        Quit
      ${EndIf}
      ExecShell "runas" "$EXEPATH" "/ALLUSERS"
      Quit
    ${EndIf}
  ${EndIf}
FunctionEnd
