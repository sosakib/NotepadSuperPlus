; The Windows setup program. Built by `cargo run -p nsp-package -- windows`, which passes
; NAME, EXE, VERSION and OUT and puts the files next to this script.
;
; It installs for the current user, so it never asks for an administrator. Run it with /S
; to install without questions.
;
; What it does to file types, and what it deliberately doesn't:
;  * Every supported type gets a class of its own with its own icon and is offered under
;    "Open with" and in the Default apps settings.
;  * A type that belongs to no program yet opens in this one. A type that has an owner
;    keeps it. Only the user hands over a type, in the Windows settings.
;  * An entry in the context menu opens any supported file, whoever owns the type.
; Removing goes through the same list and takes back only what still points here.

Unicode true
ManifestDPIAware true
ManifestSupportedOS Win10
SetCompressor /SOLID lzma
RequestExecutionLevel user

!include MUI2.nsh
!include FileFunc.nsh
!include LogicLib.nsh
!include WinVer.nsh
!include x64.nsh
!include types.nsh

!define CLASSES "Software\Classes"
!define SETTINGS "Software\NotepadSuperPlus"
!define UNINSTALL "Software\Microsoft\Windows\CurrentVersion\Uninstall\${NAME}"

Name "${NAME}"
OutFile "${OUT}"
InstallDir "$LOCALAPPDATA\${NAME}"
InstallDirRegKey HKCU "${SETTINGS}" "InstallDir"
BrandingText "${NAME} ${VERSION}"
VIProductVersion "${VERSION}.0"
VIAddVersionKey "ProductName" "${NAME}"
VIAddVersionKey "FileDescription" "${NAME} Setup"
VIAddVersionKey "FileVersion" "${VERSION}"
VIAddVersionKey "ProductVersion" "${VERSION}"
VIAddVersionKey "LegalCopyright" "MIT License"

!define MUI_ICON "app.ico"
!define MUI_UNICON "app.ico"
!define MUI_WELCOMEFINISHPAGE_BITMAP "sidebar.bmp"
!define MUI_UNWELCOMEFINISHPAGE_BITMAP "sidebar.bmp"
!define MUI_ABORTWARNING
!define MUI_WELCOMEPAGE_TEXT "This installs ${NAME} ${VERSION} for you, without administrator rights.$\r$\n$\r$\nYour settings, recent files and notes from an earlier version are kept.$\r$\n$\r$\nClick Next to continue."
!define MUI_COMPONENTSPAGE_NODESC
!define MUI_FINISHPAGE_RUN "$INSTDIR\${EXE}.exe"
!define MUI_FINISHPAGE_RUN_TEXT "Start ${NAME}"

!insertmacro MUI_PAGE_WELCOME
!insertmacro MUI_PAGE_COMPONENTS
!insertmacro MUI_PAGE_DIRECTORY
!insertmacro MUI_PAGE_INSTFILES
!insertmacro MUI_PAGE_FINISH
!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES
!insertmacro MUI_LANGUAGE "English"

; ---- File types ----

!macro ADD_TYPE EXT WHAT
  !define CLASS "NotepadSuperPlus.${EXT}"
  WriteRegStr HKCU "${CLASSES}\${CLASS}" "" "${WHAT}"
  WriteRegStr HKCU "${CLASSES}\${CLASS}\DefaultIcon" "" "$INSTDIR\icons\${EXT}.ico"
  WriteRegStr HKCU "${CLASSES}\${CLASS}\shell\open\command" "" '"$INSTDIR\${EXE}.exe" "%1"'
  WriteRegNone HKCU "${CLASSES}\.${EXT}\OpenWithProgids" "${CLASS}"
  WriteRegStr HKCU "${SETTINGS}\Capabilities\FileAssociations" ".${EXT}" "${CLASS}"
  ; Version 1 left an empty owner behind when it was removed, which hides the real one.
  ReadRegStr $0 HKCU "${CLASSES}\.${EXT}" ""
  ${If} $0 == ""
    DeleteRegValue HKCU "${CLASSES}\.${EXT}" ""
  ${EndIf}
  ReadRegStr $0 HKCR ".${EXT}" ""
  ${If} $0 == ""
    WriteRegStr HKCU "${CLASSES}\.${EXT}" "" "${CLASS}"
  ${EndIf}
  !undef CLASS
!macroend

!macro REMOVE_TYPE EXT WHAT
  DeleteRegKey HKCU "${CLASSES}\NotepadSuperPlus.${EXT}"
  DeleteRegValue HKCU "${CLASSES}\.${EXT}\OpenWithProgids" "NotepadSuperPlus.${EXT}"
  ReadRegStr $0 HKCU "${CLASSES}\.${EXT}" ""
  ${If} $0 == "NotepadSuperPlus.${EXT}"
    DeleteRegValue HKCU "${CLASSES}\.${EXT}" ""
  ${EndIf}
  DeleteRegKey /ifempty HKCU "${CLASSES}\.${EXT}\OpenWithProgids"
  DeleteRegKey /ifempty HKCU "${CLASSES}\.${EXT}"
!macroend

; The class above applies to the owner of a type only. This one is for everybody's files.
!macro ADD_MENU EXT WHAT
  !define VERB "${CLASSES}\SystemFileAssociations\.${EXT}\shell\NotepadSuperPlus"
  WriteRegStr HKCU "${VERB}" "" "Open with ${NAME}"
  WriteRegStr HKCU "${VERB}" "Icon" "$INSTDIR\${EXE}.exe"
  WriteRegStr HKCU "${VERB}\command" "" '"$INSTDIR\${EXE}.exe" "%1"'
  !undef VERB
!macroend

!macro REMOVE_MENU EXT WHAT
  DeleteRegKey HKCU "${CLASSES}\SystemFileAssociations\.${EXT}\shell\NotepadSuperPlus"
!macroend

!macro REMOVE_ICON EXT WHAT
  Delete "$INSTDIR\icons\${EXT}.ico"
!macroend

!macro REFRESH_EXPLORER
  System::Call 'shell32::SHChangeNotify(i 0x08000000, i 0, p 0, p 0)'
!macroend

; ---- Installing ----

Function .onInit
  ${IfNot} ${RunningX64}
  ${OrIfNot} ${AtLeastWin10}
    MessageBox MB_ICONSTOP|MB_OK "${NAME} needs 64 bit Windows 10 or later." /SD IDOK
    Abort
  ${EndIf}
FunctionEnd

; A running program cannot be replaced. Opening it for writing tells.
!macro WAIT_UNTIL_CLOSED UN
Function ${UN}WaitUntilClosed
  ${Do}
    ${IfNot} ${FileExists} "$INSTDIR\${EXE}.exe"
      Return
    ${EndIf}
    ClearErrors
    FileOpen $0 "$INSTDIR\${EXE}.exe" a
    ${IfNot} ${Errors}
      FileClose $0
      Return
    ${EndIf}
    MessageBox MB_RETRYCANCEL|MB_ICONEXCLAMATION "${NAME} is open. Save your work, close it, and choose Retry." /SD IDCANCEL IDRETRY +2
    Abort
  ${Loop}
FunctionEnd
!macroend
!insertmacro WAIT_UNTIL_CLOSED ""
!insertmacro WAIT_UNTIL_CLOSED "un."

Section "${NAME}" SecApp
  SectionIn RO
  Call WaitUntilClosed

  ; Version 1 registered types under other names. Its own uninstaller knows them. It
  ; keeps settings and notes unless it is asked to delete them, which it isn't here.
  ReadRegStr $1 HKCU "${UNINSTALL}" "DisplayVersion"
  ReadRegStr $2 HKCU "${UNINSTALL}" "InstallLocation"
  StrCpy $3 $1 2
  ${If} $3 == "1."
    StrCpy $4 $2 1
    ${If} $4 == '"'
      StrCpy $2 $2 -1 1
    ${EndIf}
    ${If} ${FileExists} "$2\uninstall.exe"
      DetailPrint "Removing version $1"
      ExecWait '"$2\uninstall.exe" /S _?=$2'
      ; Run this way, an uninstaller waits for the end but can't remove itself.
      Delete "$2\uninstall.exe"
      RMDir "$2"
      DeleteRegValue HKCU "${CLASSES}\.txt" "Plain Text_backup"
      DeleteRegValue HKCU "${CLASSES}\.md" "Markdown_backup"
      DeleteRegValue HKCU "${CLASSES}\.markdown" "Markdown_backup"
      DeleteRegValue HKCU "${CLASSES}\.mdown" "Markdown_backup"
      DeleteRegValue HKCU "${CLASSES}\.mkd" "Markdown_backup"
      DeleteRegValue HKCU "${CLASSES}\.mdx" "Markdown_backup"
    ${EndIf}
  ${EndIf}

  SetOutPath "$INSTDIR"
  File "app\${EXE}.exe"
  File "app\LICENSE.txt"
  SetOutPath "$INSTDIR\icons"
  File "app\icons\*.ico"
  SetOutPath "$INSTDIR"
  WriteUninstaller "$INSTDIR\uninstall.exe"
  CreateShortcut "$SMPROGRAMS\${NAME}.lnk" "$INSTDIR\${EXE}.exe"

  WriteRegStr HKCU "${SETTINGS}" "InstallDir" "$INSTDIR"
  WriteRegStr HKCU "${SETTINGS}\Capabilities" "ApplicationName" "${NAME}"
  WriteRegStr HKCU "${SETTINGS}\Capabilities" "ApplicationDescription" "Editor for Markdown, notes and code"
  WriteRegStr HKCU "${SETTINGS}\Capabilities" "ApplicationIcon" "$INSTDIR\${EXE}.exe,0"
  WriteRegStr HKCU "Software\RegisteredApplications" "${NAME}" "${SETTINGS}\Capabilities"
  WriteRegStr HKCU "${CLASSES}\Applications\${EXE}.exe" "FriendlyAppName" "${NAME}"
  WriteRegStr HKCU "${CLASSES}\Applications\${EXE}.exe\shell\open\command" "" '"$INSTDIR\${EXE}.exe" "%1"'
  !insertmacro EACH_TYPE ADD_TYPE

  WriteRegStr HKCU "${UNINSTALL}" "DisplayName" "${NAME}"
  WriteRegStr HKCU "${UNINSTALL}" "DisplayVersion" "${VERSION}"
  WriteRegStr HKCU "${UNINSTALL}" "DisplayIcon" "$INSTDIR\${EXE}.exe"
  WriteRegStr HKCU "${UNINSTALL}" "Publisher" "Notepad Super Plus contributors"
  WriteRegStr HKCU "${UNINSTALL}" "URLInfoAbout" "https://github.com/sosakib/NotepadSuperPlus"
  WriteRegStr HKCU "${UNINSTALL}" "InstallLocation" "$INSTDIR"
  WriteRegStr HKCU "${UNINSTALL}" "UninstallString" '"$INSTDIR\uninstall.exe"'
  WriteRegStr HKCU "${UNINSTALL}" "QuietUninstallString" '"$INSTDIR\uninstall.exe" /S'
  WriteRegDWORD HKCU "${UNINSTALL}" "NoModify" 1
  WriteRegDWORD HKCU "${UNINSTALL}" "NoRepair" 1
  ${GetSize} "$INSTDIR" "/S=0K" $0 $1 $2
  IntFmt $0 "0x%08X" $0
  WriteRegDWORD HKCU "${UNINSTALL}" "EstimatedSize" "$0"
  !insertmacro REFRESH_EXPLORER
SectionEnd

Section "Entry in the context menu of files" SecMenu
  !insertmacro EACH_TYPE ADD_MENU
  !insertmacro REFRESH_EXPLORER
SectionEnd

Section "Shortcut on the desktop" SecDesktop
  CreateShortcut "$DESKTOP\${NAME}.lnk" "$INSTDIR\${EXE}.exe"
SectionEnd

; ---- Removing ----

; Settings, notes and recovery copies in the application data folder stay.
Section "un.Uninstall"
  Call un.WaitUntilClosed
  !insertmacro EACH_TYPE REMOVE_TYPE
  !insertmacro EACH_TYPE REMOVE_MENU
  DeleteRegKey HKCU "${CLASSES}\Applications\${EXE}.exe"
  DeleteRegValue HKCU "Software\RegisteredApplications" "${NAME}"
  DeleteRegKey HKCU "${SETTINGS}"
  DeleteRegKey HKCU "${UNINSTALL}"
  Delete "$SMPROGRAMS\${NAME}.lnk"
  Delete "$DESKTOP\${NAME}.lnk"
  ; By name, so a folder the user picked and shares with other files is safe.
  !insertmacro EACH_TYPE REMOVE_ICON
  RMDir "$INSTDIR\icons"
  Delete "$INSTDIR\${EXE}.exe"
  Delete "$INSTDIR\LICENSE.txt"
  Delete "$INSTDIR\uninstall.exe"
  RMDir "$INSTDIR"
  !insertmacro REFRESH_EXPLORER
SectionEnd
