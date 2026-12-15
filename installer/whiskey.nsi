; Whiskey's installer (NSIS 3, Modern UI 2): for this user only, no administrator rights, so
; the launcher can update itself in place and keep its options, saves and caches beside it.
;
; Built by scripts\release.ps1:
;   makensis /DVERSION=x.y.z /DPAYLOAD=<the package's folder> /DOUTFILE=<Whiskey-Setup-x.y.z.exe> installer\whiskey.nsi
;
; Silent: Whiskey-Setup-x.y.z.exe /S [/D=C:\where\to]
;
; An install over an older one replaces the package's own files only. The uninstaller removes
; those, and what the user made (options, saves, caches, mods, downloaded libraries) only when
; asked to.

Unicode True
ManifestDPIAware True
SetCompressor /SOLID lzma
RequestExecutionLevel user

!include "MUI2.nsh"
!include "LogicLib.nsh"
!include "x64.nsh"
!include "FileFunc.nsh"

!ifndef VERSION
  !error "VERSION must be defined (/DVERSION=x.y.z)"
!endif
!ifndef PAYLOAD
  !error "PAYLOAD must be defined (/DPAYLOAD=<the package's folder>)"
!endif
!ifndef OUTFILE
  !error "OUTFILE must be defined (/DOUTFILE=<file>)"
!endif

!define APP "Whiskey"
!define PUBLISHER "The Whiskey contributors"
!define WEBSITE "https://github.com/marquezinii/whiskey"
!define APP_KEY "Software\${APP}"
!define UNINSTALL_KEY "Software\Microsoft\Windows\CurrentVersion\Uninstall\${APP}"

Name "${APP}"
OutFile "${OUTFILE}"
BrandingText "${APP} ${VERSION}"
InstallDir "$LOCALAPPDATA\Programs\${APP}"
InstallDirRegKey HKCU "${APP_KEY}" "InstallDir"
ShowInstDetails nevershow
ShowUnInstDetails nevershow

!ifndef VIVERSION
  !define VIVERSION "${VERSION}"
!endif
VIProductVersion "${VIVERSION}.0"
VIAddVersionKey "ProductName" "${APP}"
VIAddVersionKey "ProductVersion" "${VERSION}"
VIAddVersionKey "FileVersion" "${VERSION}"
VIAddVersionKey "FileDescription" "${APP} setup"
VIAddVersionKey "LegalCopyright" "GPL-3.0-or-later"

!define MUI_ICON "..\apps\launcher\res\whiskey.ico"
!define MUI_UNICON "..\apps\launcher\res\whiskey.ico"
!define MUI_ABORTWARNING
!define MUI_HEADERIMAGE
!define MUI_HEADERIMAGE_BITMAP "header.bmp"
!define MUI_HEADERIMAGE_RIGHT
!define MUI_WELCOMEFINISHPAGE_BITMAP "side.bmp"
!define MUI_UNWELCOMEFINISHPAGE_BITMAP "side.bmp"
!define MUI_COMPONENTSPAGE_NODESC
!define MUI_FINISHPAGE_RUN "$INSTDIR\Whiskey.exe"
!define MUI_FINISHPAGE_LINK "${WEBSITE}"
!define MUI_FINISHPAGE_LINK_LOCATION "${WEBSITE}"
; The licence gives rights and asks nothing to be agreed to before using the program.
!define MUI_LICENSEPAGE_BUTTON "$(^NextBtn)"
!define MUI_LICENSEPAGE_TEXT_BOTTOM "$(LicenceNote)"

!insertmacro MUI_PAGE_WELCOME
!insertmacro MUI_PAGE_LICENSE "${PAYLOAD}\LICENSE"
!insertmacro MUI_PAGE_DIRECTORY
!insertmacro MUI_PAGE_COMPONENTS
!insertmacro MUI_PAGE_INSTFILES
!insertmacro MUI_PAGE_FINISH

!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES

; The first language is the one a silent install speaks; the others are picked by Windows'.
!insertmacro MUI_LANGUAGE "English"
!insertmacro MUI_LANGUAGE "PortugueseBR"

LangString LicenceNote ${LANG_ENGLISH} "Whiskey is free software under the GNU General Public License. It holds no game files: you need your own copy of the game."
LangString LicenceNote ${LANG_PORTUGUESEBR} "O Whiskey é software livre sob a Licença Pública Geral GNU. Ele não contém arquivos do jogo: você precisa da sua própria cópia."
LangString Only64 ${LANG_ENGLISH} "Whiskey needs 64-bit Windows 10 or 11."
LangString Only64 ${LANG_PORTUGUESEBR} "O Whiskey precisa do Windows 10 ou 11 de 64 bits."
LangString Running ${LANG_ENGLISH} "Whiskey or the game is running from this folder. Close them, then press Retry."
LangString Running ${LANG_PORTUGUESEBR} "O Whiskey ou o jogo está aberto nesta pasta. Feche os dois e clique em Repetir."
LangString NotThere ${LANG_ENGLISH} "Choose a folder of your own: Whiskey keeps its options, saves and caches beside it, and Windows does not let it write under Program Files."
LangString NotThere ${LANG_PORTUGUESEBR} "Escolha uma pasta sua: o Whiskey guarda opções, saves e caches junto dele, e o Windows não deixa gravar em Arquivos de Programas."
LangString SecMain ${LANG_ENGLISH} "Whiskey (the launcher and the layer)"
LangString SecMain ${LANG_PORTUGUESEBR} "Whiskey (o launcher e a camada)"
LangString SecDesktop ${LANG_ENGLISH} "Desktop shortcut"
LangString SecDesktop ${LANG_PORTUGUESEBR} "Atalho na área de trabalho"
LangString SecStart ${LANG_ENGLISH} "Start menu shortcut"
LangString SecStart ${LANG_PORTUGUESEBR} "Atalho no menu Iniciar"
LangString RemoveData ${LANG_ENGLISH} "Also remove your options, saves, caches, mods and downloaded libraries?$\r$\n$\r$\nNo keeps them in the folder, for a later install."
LangString RemoveData ${LANG_PORTUGUESEBR} "Remover também suas opções, saves, caches, mods e bibliotecas baixadas?$\r$\n$\r$\nNão mantém tudo na pasta, para uma instalação futura."
LangString Uninstall ${LANG_ENGLISH} "Uninstall"
LangString Uninstall ${LANG_PORTUGUESEBR} "Desinstalar"

Function .onInit
  ${IfNot} ${RunningX64}
    MessageBox MB_OK|MB_ICONSTOP "$(Only64)" /SD IDOK
    Abort
  ${EndIf}
FunctionEnd

; A folder under Program Files cannot be written by the launcher without administrator rights.
Function .onVerifyInstDir
  StrLen $0 "$PROGRAMFILES64"
  StrCpy $1 "$INSTDIR" $0
  StrCmp $1 "$PROGRAMFILES64" 0 +2
    Abort
  StrLen $0 "$PROGRAMFILES32"
  StrCpy $1 "$INSTDIR" $0
  StrCmp $1 "$PROGRAMFILES32" 0 +2
    Abort
FunctionEnd

; Waits until neither program of an install at $INSTDIR is in use: a file being run cannot be
; opened for writing.
!macro WaitUntilClosed
  retry:
    ClearErrors
    ${If} ${FileExists} "$INSTDIR\Whiskey.exe"
      FileOpen $0 "$INSTDIR\Whiskey.exe" a
      ${IfNot} ${Errors}
        FileClose $0
      ${EndIf}
    ${EndIf}
    ${If} ${FileExists} "$INSTDIR\bin\whiskey.exe"
    ${AndIfNot} ${Errors}
      FileOpen $0 "$INSTDIR\bin\whiskey.exe" a
      ${IfNot} ${Errors}
        FileClose $0
      ${EndIf}
    ${EndIf}
    ${If} ${Errors}
      MessageBox MB_RETRYCANCEL|MB_ICONEXCLAMATION "$(Running)" /SD IDCANCEL IDRETRY retry
      Abort
    ${EndIf}
!macroend

Section "$(SecMain)" Main
  SectionIn RO
  !insertmacro WaitUntilClosed
  SetOutPath "$INSTDIR"
  ; What a newer version no longer has must not stay beside what it brings.
  RMDir /r "$INSTDIR\bin\shader-replace"
  RMDir /r "$INSTDIR\bin\pipeline-lists"
  File /r "${PAYLOAD}\*.*"
  WriteUninstaller "$INSTDIR\Uninstall.exe"

  WriteRegStr HKCU "${APP_KEY}" "InstallDir" "$INSTDIR"
  WriteRegStr HKCU "${UNINSTALL_KEY}" "DisplayName" "${APP}"
  WriteRegStr HKCU "${UNINSTALL_KEY}" "DisplayVersion" "${VERSION}"
  WriteRegStr HKCU "${UNINSTALL_KEY}" "Publisher" "${PUBLISHER}"
  WriteRegStr HKCU "${UNINSTALL_KEY}" "URLInfoAbout" "${WEBSITE}"
  WriteRegStr HKCU "${UNINSTALL_KEY}" "DisplayIcon" "$INSTDIR\Whiskey.exe,0"
  WriteRegStr HKCU "${UNINSTALL_KEY}" "InstallLocation" "$INSTDIR"
  WriteRegStr HKCU "${UNINSTALL_KEY}" "UninstallString" '"$INSTDIR\Uninstall.exe"'
  WriteRegStr HKCU "${UNINSTALL_KEY}" "QuietUninstallString" '"$INSTDIR\Uninstall.exe" /S'
  WriteRegDWORD HKCU "${UNINSTALL_KEY}" "NoModify" 1
  WriteRegDWORD HKCU "${UNINSTALL_KEY}" "NoRepair" 1
  ; The size of what this installer brings, not of the caches the user's play fills.
  SectionGetSize ${Main} $0
  WriteRegDWORD HKCU "${UNINSTALL_KEY}" "EstimatedSize" $0
SectionEnd

Section "$(SecDesktop)" Desktop
  CreateShortCut "$DESKTOP\${APP}.lnk" "$INSTDIR\Whiskey.exe" "" "$INSTDIR\Whiskey.exe" 0
SectionEnd

Section "$(SecStart)" StartMenu
  CreateDirectory "$SMPROGRAMS\${APP}"
  CreateShortCut "$SMPROGRAMS\${APP}\${APP}.lnk" "$INSTDIR\Whiskey.exe" "" "$INSTDIR\Whiskey.exe" 0
  CreateShortCut "$SMPROGRAMS\${APP}\$(Uninstall) ${APP}.lnk" "$INSTDIR\Uninstall.exe"
SectionEnd

Section "Uninstall"
  !insertmacro WaitUntilClosed
  Delete "$DESKTOP\${APP}.lnk"
  Delete "$DESKTOP\Whiskey - Play.lnk"
  Delete "$DESKTOP\Whiskey - Jogar.lnk"
  RMDir /r "$SMPROGRAMS\${APP}"

  ; The package's own files, and what an update put aside.
  Delete "$INSTDIR\Whiskey.exe"
  Delete "$INSTDIR\*.old"
  Delete "$INSTDIR\bin\*.old"
  Delete "$INSTDIR\bin\whiskey.exe"
  Delete "$INSTDIR\bin\SDL3.dll"
  Delete "$INSTDIR\bin\msvcp140.dll"
  Delete "$INSTDIR\bin\vcruntime140.dll"
  Delete "$INSTDIR\bin\vcruntime140_1.dll"
  RMDir /r "$INSTDIR\bin\D3D12"
  RMDir /r "$INSTDIR\bin\shader-replace"
  RMDir /r "$INSTDIR\bin\pipeline-lists"
  RMDir /r "$INSTDIR\update.part"
  Delete "$INSTDIR\LICENSE"
  Delete "$INSTDIR\README.md"
  Delete "$INSTDIR\CREDITS.md"
  Delete "$INSTDIR\CHANGELOG.md"
  Delete "$INSTDIR\THIRD-PARTY-NOTICES.md"
  Delete "$INSTDIR\Uninstall.exe"

  ; What the user made: only when asked to (never in a silent uninstall).
  MessageBox MB_YESNO|MB_ICONQUESTION|MB_DEFBUTTON2 "$(RemoveData)" /SD IDNO IDNO keep
    RMDir /r "$INSTDIR\data"
    RMDir /r "$INSTDIR\cache"
    RMDir /r "$INSTDIR\logs"
    RMDir /r "$INSTDIR\launcher"
    RMDir /r "$INSTDIR\mods"
    RMDir /r "$INSTDIR\support"
    RMDir /r "$INSTDIR\bin\dlss"
    RMDir /r "$INSTDIR\bin\fsr"
    RMDir /r "$INSTDIR\bin\streamline"
    RMDir /r "$INSTDIR\bin\xess"
    Delete "$INSTDIR\options.ini"
    Delete "$INSTDIR\bindings.ini"
    Delete "$INSTDIR\background.*"
  keep:
  ; Each folder only if nothing is left in it.
  RMDir "$INSTDIR\bin"
  RMDir "$INSTDIR"

  DeleteRegKey HKCU "${UNINSTALL_KEY}"
  DeleteRegKey HKCU "${APP_KEY}"
SectionEnd
