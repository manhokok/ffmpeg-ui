; =====================================================================
;  Inno Setup Script — FFmpeg Studio v2.3.0 (Open Source Rust Edition)
;  Author: ManhLuu — Sinh vien lop 06UDPM1, Truong Cao dang Ly Thai To (lic.edu.vn)
;  GitHub: https://github.com/manhokok (MIT License)
;  Output: dist\FFmpegStudio-Setup.exe (Installer Edition)
; =====================================================================

#define MyAppName "FFmpeg Studio"
#define MyAppVersion "3.0.0"
#define MyAppPublisher "ManhLuu (06UDPM1 — lic.edu.vn)"
#define MyAppURL "https://github.com/manhokok/ffmpeg-ui"
#define MyAppSchoolURL "https://lic.edu.vn"
#define MyAppExeName "FFmpegStudio.exe"

[Setup]
AppId={{8D4F51A2-7B9C-4E12-A3B4-MANHLUU00001}
AppName={#MyAppName}
AppVersion={#MyAppVersion}
AppVerName={#MyAppName} {#MyAppVersion} — ManhLuu
AppPublisher={#MyAppPublisher}
AppPublisherURL={#MyAppURL}
AppSupportURL={#MyAppSchoolURL}
AppUpdatesURL={#MyAppURL}
SetupIconFile=..\assets\app_icon.ico
LicenseFile=..\LICENSE
DefaultDirName={autopf}\ManhLuu\FFmpegStudio
DefaultGroupName=FFmpeg Studio (ManhLuu)
DisableProgramGroupPage=yes
OutputDir=..\dist
OutputBaseFilename=FFmpegStudio-Setup
Compression=lzma2/ultra64
SolidCompression=yes
WizardStyle=modern
PrivilegesRequired=lowest
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible

[Languages]
Name: "english"; MessagesFile: "compiler:Default.isl"

[Tasks]
Name: "desktopicon"; Description: "Tao bieu tuong ngoai man hinh Desktop"; GroupDescription: "Tuy chon bo sung:"
Name: "contextmenu"; Description: "Them 'Mo nhanh bang FFmpeg Studio (ManhLuu)' vao menu chuot phai Windows"; GroupDescription: "Tuy chon bo sung:"

[Files]
Source: "..\dist\{#MyAppExeName}"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\README.md"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\LICENSE"; DestDir: "{app}"; Flags: ignoreversion

[Icons]
Name: "{group}\{#MyAppName}"; Filename: "{app}\{#MyAppExeName}"
Name: "{group}\Go cai dat {#MyAppName}"; Filename: "{uninstallexe}"
Name: "{autodesktop}\{#MyAppName}"; Filename: "{app}\{#MyAppExeName}"; Tasks: desktopicon

[Registry]
Root: HKCU; Subkey: "Software\Classes\*\shell\FFmpegStudioManhLuu"; ValueType: string; ValueName: ""; ValueData: "Mo nhanh bang FFmpeg Studio (ManhLuu)"; Tasks: contextmenu; Flags: uninsdeletekey
Root: HKCU; Subkey: "Software\Classes\*\shell\FFmpegStudioManhLuu"; ValueType: string; ValueName: "Icon"; ValueData: "{app}\{#MyAppExeName}"; Tasks: contextmenu
Root: HKCU; Subkey: "Software\Classes\*\shell\FFmpegStudioManhLuu\command"; ValueType: string; ValueName: ""; ValueData: """{app}\{#MyAppExeName}"" ""%1"""; Tasks: contextmenu

[Run]
Filename: "{app}\{#MyAppExeName}"; Description: "Khoi chay {#MyAppName} ngay"; Flags: nowait postinstall skipifsilent
