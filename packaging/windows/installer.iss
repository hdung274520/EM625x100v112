; Inno Setup script: per-user installer, no administrator rights needed.
; Build from the repository root after `cargo build --release`:
;   ISCC /DAppVersion=2.0.0 packaging\windows\installer.iss

#define AppName "Nplay AIM"
#define AppExe "nplayaim.exe"
#ifndef AppVersion
  #define AppVersion "0.0.0"
#endif

[Setup]
; The same id as the former Python build, so that installing replaces it.
AppId={{6E2B6C1A-4F0D-4C7B-9C55-0E1A6D2B5A10}
AppName={#AppName}
AppVersion={#AppVersion}
AppPublisher=Nplay AIM (community)
DefaultDirName={localappdata}\Programs\NplayAIM
DefaultGroupName={#AppName}
DisableProgramGroupPage=yes
PrivilegesRequired=lowest
SourceDir=..\..
OutputDir=target\installer
OutputBaseFilename=NplayAIM-Setup-{#AppVersion}
SetupIconFile=packaging\windows\icon.ico
UninstallDisplayIcon={app}\{#AppExe}
LicenseFile=LICENSE
Compression=lzma2
SolidCompression=yes
WizardStyle=modern
CloseApplications=force
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible

[Tasks]
Name: "desktopicon"; Description: "Tạo biểu tượng trên màn hình nền"; Flags: unchecked
Name: "autostart"; Description: "Chạy nền khi đăng nhập Windows (icon khay, báo DPI, cảnh báo pin)"

[InstallDelete]
Type: files; Name: "{app}\Nplay AIM.exe"

[Files]
Source: "target\release\{#AppExe}"; DestDir: "{app}"; Flags: ignoreversion
Source: "LICENSE"; DestDir: "{app}\licenses"
Source: "assets\fonts\*.txt"; DestDir: "{app}\licenses"

[Icons]
Name: "{group}\{#AppName}"; Filename: "{app}\{#AppExe}"
Name: "{group}\Gỡ cài đặt {#AppName}"; Filename: "{uninstallexe}"
Name: "{userdesktop}\{#AppName}"; Filename: "{app}\{#AppExe}"; Tasks: desktopicon

[Registry]
; The value that the app's own autostart option toggles; removed on uninstall.
Root: HKCU; Subkey: "Software\Microsoft\Windows\CurrentVersion\Run"; ValueType: string; \
  ValueName: "{#AppName}"; ValueData: """{app}\{#AppExe}"" --background"; Tasks: autostart; \
  Flags: uninsdeletevalue
Root: HKCU; Subkey: "Software\Microsoft\Windows\CurrentVersion\Run"; ValueName: "{#AppName}"; \
  Flags: dontcreatekey uninsdeletevalue

[Run]
Filename: "{app}\{#AppExe}"; Description: "Mở {#AppName}"; Flags: nowait postinstall skipifsilent

[UninstallRun]
Filename: "taskkill.exe"; Parameters: "/f /im {#AppExe}"; Flags: runhidden; RunOnceId: "KillApp"
