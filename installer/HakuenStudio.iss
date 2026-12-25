#define AppName "Hakuen Studio"
#define AppVersion "0.1.0"
#define AppExeName "hakuen-studio.exe"

[Setup]
AppId={{A80D2A60-7CB3-4E76-9775-895B535DD4D5}
AppName={#AppName}
AppVersion={#AppVersion}
AppPublisher=Hakuen Studio
DefaultDirName={localappdata}\Programs\Hakuen Studio
DefaultGroupName=Hakuen Studio
DisableProgramGroupPage=yes
PrivilegesRequired=lowest
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
OutputDir=..\dist
OutputBaseFilename=HakuenStudio-Setup-{#AppVersion}-x64
SetupIconFile=..\assets\app.ico
UninstallDisplayIcon={app}\{#AppExeName}
Compression=lzma2/max
SolidCompression=yes
WizardStyle=modern
CloseApplications=yes
RestartApplications=no
VersionInfoDescription=Hakuen Studio Installer
VersionInfoProductName=Hakuen Studio

[Tasks]
Name: "desktopicon"; Description: "Buat shortcut di Desktop"; GroupDescription: "Shortcut tambahan:"; Flags: unchecked

[Files]
Source: "..\target\x86_64-pc-windows-gnu\release\{#AppExeName}"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\target\x86_64-pc-windows-gnu\release\onnxruntime.dll"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\target\x86_64-pc-windows-gnu\release\onnxruntime_providers_shared.dll"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\runtime\espeak-ng\*"; DestDir: "{app}\runtime\espeak-ng"; Flags: ignoreversion recursesubdirs createallsubdirs
Source: "..\README.md"; DestDir: "{app}"; Flags: ignoreversion

[InstallDelete]
Type: files; Name: "{app}\kokoro-studio.exe"

[Icons]
Name: "{autoprograms}\Hakuen Studio"; Filename: "{app}\{#AppExeName}"; WorkingDir: "{app}"
Name: "{autodesktop}\Hakuen Studio"; Filename: "{app}\{#AppExeName}"; WorkingDir: "{app}"; Tasks: desktopicon

[Run]
Filename: "{app}\{#AppExeName}"; Description: "Jalankan Hakuen Studio"; Flags: nowait postinstall skipifsilent
