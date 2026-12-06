; =====================================================================
;  NSIS Installer Script — FFmpeg Studio (Open Source Rust Edition)
;  Author: ManhLuu — https://github.com/manhokok (MIT License)
;  Output: dist/FFmpegStudio-Setup.exe (Installer Edition)
; =====================================================================

Unicode true
!include "MUI2.nsh"

!define APP_NAME "FFmpeg Studio"
!define APP_VERSION "3.0.0"
!define APP_PUBLISHER "ManhLuu"
!define APP_EXE "FFmpegStudio.exe"
!define APP_URL "https://github.com/manhokok/ffmpeg-ui"
!define APP_SCHOOL_URL "https://lic.edu.vn"
!define APP_EMAIL "yanagifumimitsu@gmail.com"
!define UNINST_KEY "Software\Microsoft\Windows\CurrentVersion\Uninstall\FFmpegStudioManhLuu"

Name "${APP_NAME} ${APP_VERSION} — ${APP_PUBLISHER}"
OutFile "..\dist\FFmpegStudio-Setup.exe"
InstallDir "$LOCALAPPDATA\ManhLuu\FFmpegStudio"
InstallDirRegKey HKCU "Software\ManhLuu\FFmpegStudio" "InstallDir"
RequestExecutionLevel user
SetCompressor /SOLID lzma

VIProductVersion "3.0.0.0"
VIAddVersionKey "ProductName" "FFmpeg Studio v3.0.0 Installer (Open Source Rust NLE Edition)"
VIAddVersionKey "CompanyName" "ManhLuu — Lop 06UDPM1, Truong Cao dang Ly Thai To (lic.edu.vn)"
VIAddVersionKey "FileDescription" "Bo cai dat FFmpeg Studio v3.0.0 Open Source by ManhLuu"
VIAddVersionKey "LegalCopyright" "Copyright (C) 2026 ManhLuu (06UDPM1 - lic.edu.vn) - MIT Open Source"
VIAddVersionKey "Comments" "GitHub: https://github.com/manhokok/ffmpeg-ui | School: https://lic.edu.vn | Telegram: @FumiMitsu | PayPal: @yanagifumimitsu"
VIAddVersionKey "FileVersion" "3.0.0.0"
VIAddVersionKey "ProductVersion" "3.0.0.0"

!define MUI_ICON "..\assets\app_icon.ico"
!define MUI_UNICON "..\assets\app_icon.ico"
!define MUI_ABORTWARNING
!define MUI_WELCOMEPAGE_TITLE "Chao mung den voi ${APP_NAME} ${APP_VERSION} (${APP_PUBLISHER})"
!define MUI_WELCOMEPAGE_TEXT "Phan mem ma nguon mo 100% (MIT License) viet bang Rust.$\r$\nHo tro Preset thong minh (TikTok/YouTube/Discord/WebP/AVIF/GIF HQ), Cat sieu toc (-c copy), Xoa Metadata, Loc on/Loudnorm, Eco Mode, Auto-Updater & Menu chuot phai Windows.$\r$\n$\r$\nTac gia: ManhLuu — Sinh vien lop 06UDPM1, Truong Cao dang Ly Thai To$\r$\nWebsite truong: https://lic.edu.vn$\r$\nGitHub Open Source: https://github.com/manhokok$\r$\nGmail: yanagifumimitsu@gmail.com | Telegram: @FumiMitsu | PayPal: @yanagifumimitsu"
!define MUI_FINISHPAGE_RUN "$INSTDIR\${APP_EXE}"
!define MUI_FINISHPAGE_RUN_TEXT "Mo ${APP_NAME} ngay bay gio"

!insertmacro MUI_PAGE_WELCOME
!insertmacro MUI_PAGE_LICENSE "..\LICENSE"
!insertmacro MUI_PAGE_DIRECTORY
!insertmacro MUI_PAGE_COMPONENTS
!insertmacro MUI_PAGE_INSTFILES
!insertmacro MUI_PAGE_FINISH

!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES

!insertmacro MUI_LANGUAGE "English"
!insertmacro MUI_LANGUAGE "Vietnamese"

Section "FFmpeg Studio (Bat buoc)" SecCore
  SectionIn RO
  SetOutPath "$INSTDIR"
  File "..\dist\FFmpegStudio.exe"
  File "..\README.md"
  File "..\LICENSE"

  WriteRegStr HKCU "Software\ManhLuu\FFmpegStudio" "InstallDir" "$INSTDIR"
  WriteRegStr HKCU "${UNINST_KEY}" "DisplayName" "${APP_NAME} (Open Source — ManhLuu)"
  WriteRegStr HKCU "${UNINST_KEY}" "Publisher" "${APP_PUBLISHER}"
  WriteRegStr HKCU "${UNINST_KEY}" "DisplayVersion" "${APP_VERSION}"
  WriteRegStr HKCU "${UNINST_KEY}" "URLInfoAbout" "${APP_URL}"
  WriteRegStr HKCU "${UNINST_KEY}" "HelpLink" "mailto:${APP_EMAIL}"
  WriteRegStr HKCU "${UNINST_KEY}" "UninstallString" '"$INSTDIR\Uninstall.exe"'
  WriteRegStr HKCU "${UNINST_KEY}" "DisplayIcon" "$INSTDIR\${APP_EXE}"
  WriteUninstaller "$INSTDIR\Uninstall.exe"

  CreateDirectory "$SMPROGRAMS\FFmpeg Studio (ManhLuu)"
  CreateShortcut "$SMPROGRAMS\FFmpeg Studio (ManhLuu)\FFmpeg Studio.lnk" "$INSTDIR\${APP_EXE}" "" "$INSTDIR\${APP_EXE}" 0
  CreateShortcut "$SMPROGRAMS\FFmpeg Studio (ManhLuu)\Uninstall FFmpeg Studio.lnk" "$INSTDIR\Uninstall.exe" "" "$INSTDIR\Uninstall.exe" 0
SectionEnd

Section "Tao bieu tuong tren Desktop" SecDesktop
  CreateShortcut "$DESKTOP\FFmpeg Studio.lnk" "$INSTDIR\${APP_EXE}" "" "$INSTDIR\${APP_EXE}" 0
SectionEnd

Section "Them vao menu chuot phai Windows Explorer" SecContext
  WriteRegStr HKCU "Software\Classes\*\shell\FFmpegStudioManhLuu" "" "Mo nhanh bang FFmpeg Studio (ManhLuu)"
  WriteRegStr HKCU "Software\Classes\*\shell\FFmpegStudioManhLuu" "Icon" "$INSTDIR\${APP_EXE}"
  WriteRegStr HKCU "Software\Classes\*\shell\FFmpegStudioManhLuu\command" "" '"$INSTDIR\${APP_EXE}" "%1"'
SectionEnd

Section "Uninstall"
  Delete "$INSTDIR\${APP_EXE}"
  Delete "$INSTDIR\README.md"
  Delete "$INSTDIR\LICENSE"
  Delete "$INSTDIR\Uninstall.exe"
  RMDir "$INSTDIR"

  Delete "$DESKTOP\FFmpeg Studio.lnk"
  Delete "$SMPROGRAMS\FFmpeg Studio (ManhLuu)\FFmpeg Studio.lnk"
  Delete "$SMPROGRAMS\FFmpeg Studio (ManhLuu)\Uninstall FFmpeg Studio.lnk"
  RMDir "$SMPROGRAMS\FFmpeg Studio (ManhLuu)"

  DeleteRegKey HKCU "${UNINST_KEY}"
  DeleteRegKey HKCU "Software\ManhLuu\FFmpegStudio"
  DeleteRegKey HKCU "Software\Classes\*\shell\FFmpegStudioManhLuu"
SectionEnd
