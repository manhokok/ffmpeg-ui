; =====================================================================
;  Inno Setup Script — FFmpeg Studio (Rust Edition) by ManhLuu
;  Output: dist\FFmpegStudio-Setup.exe (Installer Edition)
; =====================================================================

#define MyAppName "FFmpeg Studio"
#define MyAppVersion "2.0.0"
#define MyAppPublisher "ManhLuu"
#define MyAppURL "https://t.me/FumiMitsu"
#define MyAppExeName "FFmpegStudio.exe"

[Setup]
AppId={{8D4F51A2-7B9C-4E12-A3B4-MANHLUU00001}
AppName={#MyAppName}
AppVersion={#MyAppVersion}
AppVerName={#MyAppName} {#MyAppVersion} — ManhLuu
AppPublisher={#MyAppPublisher}
AppPublisherURL={#MyAppURL}
AppSupportURL=mailto:yanagifumimitsu@gmail.com
AppUpdatesURL={#MyAppURL}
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
Name: "desktopicon"; Description: "Tạo biểu tượng ngoài màn hình Desktop"; GroupDescription: "Tùy chọn bổ sung:"
Name: "contextmenu"; Description: "Thêm 'Chuyển đổi bằng FFmpeg Studio' vào menu chuột phải Windows"; GroupDescription: "Tùy chọn bổ sung:"

[Files]
Source: "..\target\release\{#MyAppExeName}"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\README.md"; DestDir: "{app}"; Flags: ignoreversion

[Icons]
Name: "{group}\{#MyAppName}"; Filename: "{app}\{#MyAppExeName}"
Name: "{group}\Gỡ cài đặt {#MyAppName}"; Filename: "{uninstallexe}"
Name: "{autodesktop}\{#MyAppName}"; Filename: "{app}\{#MyAppExeName}"; Tasks: desktopicon

[Registry]
; Optional Windows Explorer right-click integration
Root: HKCU; Subkey: "Software\Classes\*\shell\FFmpegStudioManhLuu"; ValueType: string; ValueName: ""; ValueData: "Chuyển đổi bằng FFmpeg Studio (ManhLuu)"; Tasks: contextmenu; Flags: uninsdeletekey
Root: HKCU; Subkey: "Software\Classes\*\shell\FFmpegStudioManhLuu\command"; ValueType: string; ValueName: ""; ValueData: """{app}\{#MyAppExeName}"" ""%1"""; Tasks: contextmenu

[Run]
Filename: "{app}\{#MyAppExeName}"; Description: "Khởi chạy {#MyAppName} ngay"; Flags: nowait postinstall skipifsilent
