; Projekt per-user installer (NSIS, built on a Linux runner with makensis).
;
; Usage (from the repository root):
;   makensis -DVERSION=X.Y.Z -DSTAGING=dist/windows -DOUTFILE=sortie/Projekt-X.Y.Z-windows-x64-setup.exe \
;            packaging/windows/projekt.nsi
; STAGING holds the same layout as the zip: Projekt\, "Projekt Link.vst3"\, Claude\.
;
; Installs into %LOCALAPPDATA%\Programs\Projekt without administrator rights, so the
; self-updater (module update/ of projekt-app) can replace files in place. Only the optional
; VST3 plugin goes to %CommonProgramFiles%\VST3 and only that step asks for elevation.

Unicode true
!ifndef VERSION
  !error "VERSION is required (-DVERSION=X.Y.Z)"
!endif
!ifndef STAGING
  !define STAGING "dist/windows"
!endif
!ifndef OUTFILE
  !define OUTFILE "Projekt-${VERSION}-windows-x64-setup.exe"
!endif
!ifndef ICON
  !define ICON "..\..\crates\projekt-app\assets\icons\projekt.ico"
!endif

!define APP "Projekt"
!define PUBLISHER "JibayMcs"
!define UNINST_KEY "Software\Microsoft\Windows\CurrentVersion\Uninstall\Projekt"
!define SITE "https://projekt.jibaymcs.fr"

Name "${APP} ${VERSION}"
OutFile "${OUTFILE}"
InstallDir "$LOCALAPPDATA\Programs\Projekt"
InstallDirRegKey HKCU "Software\Projekt" "InstallDir"
RequestExecutionLevel user
SetCompressor /SOLID lzma
BrandingText "Projekt ${VERSION}"

VIProductVersion "${VERSION}.0"
VIAddVersionKey /LANG=1036 "ProductName" "Projekt"
VIAddVersionKey /LANG=1036 "CompanyName" "${PUBLISHER}"
VIAddVersionKey /LANG=1036 "FileDescription" "Installateur de Projekt"
VIAddVersionKey /LANG=1036 "FileVersion" "${VERSION}"
VIAddVersionKey /LANG=1036 "LegalCopyright" "Projekt"
VIAddVersionKey /LANG=1036 "ProductVersion" "${VERSION}"

!include "MUI2.nsh"
!include "LogicLib.nsh"
!include "x64.nsh"

!define MUI_ICON "${ICON}"
!define MUI_UNICON "${ICON}"
!define MUI_ABORTWARNING
!define MUI_FINISHPAGE_RUN "$INSTDIR\projekt.exe"
!define MUI_FINISHPAGE_RUN_TEXT "Lancer Projekt"

!insertmacro MUI_PAGE_WELCOME
!insertmacro MUI_PAGE_COMPONENTS
!insertmacro MUI_PAGE_DIRECTORY
!insertmacro MUI_PAGE_INSTFILES
!insertmacro MUI_PAGE_FINISH
!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES
!insertmacro MUI_LANGUAGE "French"

Function .onInit
  ${IfNot} ${RunningX64}
    MessageBox MB_OK|MB_ICONSTOP "Projekt nécessite un Windows 64 bits."
    Abort
  ${EndIf}
  SetRegView 64
FunctionEnd

Function un.onInit
  SetRegView 64
FunctionEnd

Section "Projekt (obligatoire)" SecApp
  SectionIn RO
  SetOutPath "$INSTDIR"
  File /r "${STAGING}/Projekt/*.*"
  WriteUninstaller "$INSTDIR\uninstall.exe"

  ; Start menu shortcut (always).
  CreateShortcut "$SMPROGRAMS\Projekt.lnk" "$INSTDIR\projekt.exe" "" "$INSTDIR\projekt.exe" 0

  ; "Installed apps" entry (per user).
  WriteRegStr HKCU "Software\Projekt" "InstallDir" "$INSTDIR"
  WriteRegStr HKCU "${UNINST_KEY}" "DisplayName" "Projekt"
  WriteRegStr HKCU "${UNINST_KEY}" "DisplayVersion" "${VERSION}"
  WriteRegStr HKCU "${UNINST_KEY}" "Publisher" "${PUBLISHER}"
  WriteRegStr HKCU "${UNINST_KEY}" "DisplayIcon" "$INSTDIR\projekt.exe"
  WriteRegStr HKCU "${UNINST_KEY}" "InstallLocation" "$INSTDIR"
  WriteRegStr HKCU "${UNINST_KEY}" "UninstallString" '"$INSTDIR\uninstall.exe"'
  WriteRegStr HKCU "${UNINST_KEY}" "QuietUninstallString" '"$INSTDIR\uninstall.exe" /S'
  WriteRegStr HKCU "${UNINST_KEY}" "URLInfoAbout" "${SITE}"
  WriteRegDWORD HKCU "${UNINST_KEY}" "NoModify" 1
  WriteRegDWORD HKCU "${UNINST_KEY}" "NoRepair" 1
SectionEnd

Section "Raccourci sur le bureau" SecDesktop
  CreateShortcut "$DESKTOP\Projekt.lnk" "$INSTDIR\projekt.exe" "" "$INSTDIR\projekt.exe" 0
SectionEnd

Section "Dossier Claude (outils pour Claude)" SecClaude
  SetOutPath "$INSTDIR\Claude"
  File /r "${STAGING}/Claude/*.*"
SectionEnd

Section /o "Plugin VST3 Projekt Link (demande les droits administrateur)" SecVst3
  ; Extracted to a temporary folder, then copied by an elevated xcopy: only this step elevates.
  SetOutPath "$PLUGINSDIR\vst3"
  File /r "${STAGING}/Projekt Link.vst3/*.*"
  ExecShellWait "runas" "$SYSDIR\xcopy.exe" '"$PLUGINSDIR\vst3\*" "$COMMONFILES64\VST3\Projekt Link.vst3\" /E /I /Y /Q' SW_HIDE
  ${If} ${FileExists} "$COMMONFILES64\VST3\Projekt Link.vst3\*.*"
    WriteRegDWORD HKCU "Software\Projekt" "Vst3Installed" 1
  ${Else}
    MessageBox MB_OK|MB_ICONEXCLAMATION "Le plugin VST3 n'a pas été installé (droits administrateur refusés ?). Le reste de Projekt est installé."
  ${EndIf}
SectionEnd

!insertmacro MUI_FUNCTION_DESCRIPTION_BEGIN
  !insertmacro MUI_DESCRIPTION_TEXT ${SecApp} "L'application Projekt, installée pour votre compte seulement : elle peut se mettre à jour toute seule."
  !insertmacro MUI_DESCRIPTION_TEXT ${SecDesktop} "Ajoute un raccourci Projekt sur le bureau."
  !insertmacro MUI_DESCRIPTION_TEXT ${SecClaude} "Les fichiers qui relient Claude à Projekt."
  !insertmacro MUI_DESCRIPTION_TEXT ${SecVst3} "Installe Projekt Link.vst3 dans le dossier VST3 commun de Windows. Windows demandera les droits administrateur."
!insertmacro MUI_FUNCTION_DESCRIPTION_END

Section "Uninstall"
  ; The app may have been updated in place: remove the whole install folder.
  Delete "$SMPROGRAMS\Projekt.lnk"
  Delete "$DESKTOP\Projekt.lnk"

  ReadRegDWORD $0 HKCU "Software\Projekt" "Vst3Installed"
  ${If} $0 == 1
    ExecShellWait "runas" "$SYSDIR\cmd.exe" '/c rmdir /s /q "$COMMONFILES64\VST3\Projekt Link.vst3"' SW_HIDE
  ${EndIf}

  RMDir /r "$INSTDIR"
  DeleteRegKey HKCU "${UNINST_KEY}"
  DeleteRegKey HKCU "Software\Projekt"
SectionEnd
