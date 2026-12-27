; The installer for Windows: ISCC /DAppVersion=x.y.z packaging\windows\bollino.iss
#ifndef AppVersion
  #define AppVersion "0.0.0"
#endif

[Setup]
AppId={{A7F0BABA-57D7-43E4-A1C7-39CD52FD1C02}
AppName=Bollino
AppVersion={#AppVersion}
AppPublisher=Emiliano Chirchiano
DefaultDirName={autopf}\Bollino
DefaultGroupName=Bollino
OutputDir=..\..\dist
OutputBaseFilename=Bollino-{#AppVersion}-setup
SetupIconFile=..\..\assets\icon.ico
UninstallDisplayIcon={app}\icon.ico
LicenseFile=..\..\LICENSE
Compression=lzma2
SolidCompression=yes
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
PrivilegesRequiredOverridesAllowed=dialog
WizardStyle=modern

[Languages]
Name: "it"; MessagesFile: "compiler:Languages\Italian.isl"
Name: "en"; MessagesFile: "compiler:Default.isl"

[Tasks]
Name: "desktopicon"; Description: "{cm:CreateDesktopIcon}"; GroupDescription: "{cm:AdditionalIcons}"; Flags: unchecked

[Files]
Source: "..\..\target\release\bollino.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\..\assets\icon.ico"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\..\LICENSE"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\..\README.md"; DestDir: "{app}"; Flags: ignoreversion

[Icons]
Name: "{group}\Bollino"; Filename: "{app}\bollino.exe"; IconFilename: "{app}\icon.ico"
Name: "{autodesktop}\Bollino"; Filename: "{app}\bollino.exe"; IconFilename: "{app}\icon.ico"; Tasks: desktopicon

[Run]
Filename: "{app}\bollino.exe"; Description: "{cm:LaunchProgram,Bollino}"; Flags: nowait postinstall skipifsilent
