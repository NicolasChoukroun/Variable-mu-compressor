; Variable MU Compressor - the Windows installer.
;
; Built by buildwin.ps1, which passes every value as a /D define, so nothing here has to
; be kept in step by hand:
;
;   /DVERSION=0.1.4  /DBUILD=7  /DAPPVER=0.1.4.7
;   /DSTAGE=<binaries folder>   /DOUTFILE=<the .exe to write>
;   /DNOAPP=1  (when the build made no standalone application)
;
; The defaults below are what a hand-run makensis uses.
;
; Where things go, and why:
;   C:\Program Files\Variable MU Compressor\        the standalone app
;   C:\Program Files\Common Files\VST3\<product>\   the VST3 bundle
;   C:\Program Files\Common Files\CLAP\<name>.clap  the CLAP
;
; The VST3 is installed into a folder of its own, named after the product, so a
; development build installed by buildwin.ps1 and an installed one cannot end up side by
; side as two copies of one class id.

!define PRODUCT_NAME "Variable MU Compressor"
!define PRODUCT_SLUG "VariableMUCompressor"

; **Guarded, because the build passes these on the command line.** `buildwin.ps1` runs
; makensis with /DVERSION /DBUILD /DAPPVER, and a bare `!define` of a name that is already
; defined is a hard error -- "!define: "VERSION" already defined!" -- which aborts the
; script before a single line of it runs. The defaults below still matter: the version
; bump rewrites the VERSION line, so a hand-run makensis gets the right number.
!ifndef VERSION
  !define VERSION "0.1.22"
!endif
!ifndef BUILD
  !define BUILD "1"
!endif
!ifndef APPVER
  !define APPVER "0.1.22.0"
!endif
!ifndef STAGE
  !define STAGE "..\binaries"
!endif
!ifndef OUTFILE
  !define OUTFILE "..\binaries\${PRODUCT_SLUG}-${VERSION}-setup.exe"
!endif

Unicode true
SetCompressor /SOLID lzma
Name "${PRODUCT_NAME} ${VERSION}"
OutFile "${OUTFILE}"
InstallDir "$PROGRAMFILES64\${PRODUCT_NAME}"
InstallDirRegKey HKLM "Software\${PRODUCT_SLUG}" "InstallDir"
RequestExecutionLevel admin
ShowInstDetails show
ShowUninstDetails show

VIProductVersion "${APPVER}"
VIAddVersionKey "ProductName" "${PRODUCT_NAME}"
VIAddVersionKey "FileDescription" "${PRODUCT_NAME} setup"
VIAddVersionKey "FileVersion" "${APPVER}"
VIAddVersionKey "ProductVersion" "${VERSION}"
VIAddVersionKey "LegalCopyright" "Copyright (C) 2026 Nicolas Choukroun. All rights reserved."

!include "MUI2.nsh"
!include "x64.nsh"

!define MUI_ABORTWARNING
!define MUI_FINISHPAGE_RUN
!define MUI_FINISHPAGE_RUN_TEXT "Open ${PRODUCT_NAME}"
!define MUI_FINISHPAGE_RUN_FUNCTION LaunchApp

!insertmacro MUI_PAGE_WELCOME
!insertmacro MUI_PAGE_COMPONENTS
!insertmacro MUI_PAGE_DIRECTORY
!insertmacro MUI_PAGE_INSTFILES
!insertmacro MUI_PAGE_FINISH

!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES

!insertmacro MUI_LANGUAGE "English"

; The plugin folders. 64-bit Windows only: a VST3 built for x86_64-win has no business in
; the 32-bit Common Files folder, where a 32-bit host would find it and fail to load it.
!define VST3_ROOT "$COMMONFILES64\VST3"
!define CLAP_ROOT "$COMMONFILES64\CLAP"
!define VST3_DIR  "${VST3_ROOT}\${PRODUCT_NAME}"
!define VST3_BUNDLE "${VST3_DIR}\${PRODUCT_NAME}.vst3"
!define CLAP_FILE "${CLAP_ROOT}\${PRODUCT_NAME}.clap"

Function LaunchApp
  !ifndef NOAPP
    ${If} ${FileExists} "$INSTDIR\${PRODUCT_NAME}.exe"
      ExecShell "open" "$INSTDIR\${PRODUCT_NAME}.exe"
    ${EndIf}
  !endif
FunctionEnd

Section "Standalone application" SecApp
  !ifndef NOAPP
    SectionIn RO
    SetOutPath "$INSTDIR"
    File "${STAGE}\${PRODUCT_NAME}.exe"
  !else
    ; The build made no app; the section stays so the component list does not change
    ; shape between builds, and says so plainly.
    SetOutPath "$INSTDIR"
  !endif
SectionEnd

Section "VST3 plug-in" SecVst3
  SectionIn RO
  SetOutPath "${VST3_BUNDLE}"
  File /r "${STAGE}\${PRODUCT_NAME}.vst3\*.*"
SectionEnd

Section "CLAP plug-in" SecClap
  SectionIn RO
  SetOutPath "${CLAP_ROOT}"
  File "${STAGE}\${PRODUCT_NAME}.clap"
SectionEnd

Section -Post
  WriteUninstaller "$INSTDIR\uninstall.exe"
  WriteRegStr HKLM "Software\${PRODUCT_SLUG}" "InstallDir" "$INSTDIR"
  WriteRegStr HKLM "Software\${PRODUCT_SLUG}" "Version" "${VERSION}"

  WriteRegStr HKLM "Software\Microsoft\Windows\CurrentVersion\Uninstall\${PRODUCT_SLUG}" \
    "DisplayName" "${PRODUCT_NAME}"
  WriteRegStr HKLM "Software\Microsoft\Windows\CurrentVersion\Uninstall\${PRODUCT_SLUG}" \
    "DisplayVersion" "${VERSION}"
  WriteRegStr HKLM "Software\Microsoft\Windows\CurrentVersion\Uninstall\${PRODUCT_SLUG}" \
    "Publisher" "Variable MU"
  WriteRegStr HKLM "Software\Microsoft\Windows\CurrentVersion\Uninstall\${PRODUCT_SLUG}" \
    "DisplayIcon" "$INSTDIR\${PRODUCT_NAME}.exe"
  WriteRegStr HKLM "Software\Microsoft\Windows\CurrentVersion\Uninstall\${PRODUCT_SLUG}" \
    "UninstallString" "$INSTDIR\uninstall.exe"
  WriteRegDWORD HKLM "Software\Microsoft\Windows\CurrentVersion\Uninstall\${PRODUCT_SLUG}" \
    "NoModify" 1
  WriteRegDWORD HKLM "Software\Microsoft\Windows\CurrentVersion\Uninstall\${PRODUCT_SLUG}" \
    "NoRepair" 1
SectionEnd

Section "Uninstall"
  ; **The plug-in folders, before the app.** A host that has the plug-in loaded holds the
  ; DLL open, and the delete then fails for the whole folder. Removing the bundle first
  ; leaves the app's uninstaller runnable, which is the more useful failure.
  RMDir /r "${VST3_DIR}"
  Delete "${CLAP_FILE}"

  Delete "$INSTDIR\${PRODUCT_NAME}.exe"
  Delete "$INSTDIR\uninstall.exe"
  RMDir "$INSTDIR"

  DeleteRegKey HKLM "Software\Microsoft\Windows\CurrentVersion\Uninstall\${PRODUCT_SLUG}"
  DeleteRegKey HKLM "Software\${PRODUCT_SLUG}"
SectionEnd
