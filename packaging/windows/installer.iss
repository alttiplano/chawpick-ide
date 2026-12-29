[Setup]
AppId={#MachineName}
AppName={#DisplayName}
AppVersion={#AppVer}
VersionInfoVersion={#AppVer}.0
VersionInfoProductName={#DisplayName}
PrivilegesRequired=lowest
ArchitecturesAllowed={#NativeArch}
ArchitecturesInstallIn64BitMode={#NativeArch}
DefaultDirName={localappdata}\Programs\{#MachineName}
DisableDirPage=no
AllowNetworkDrive=no
AllowUNCPath=no
DisableProgramGroupPage=yes
UsePreviousTasks=yes
UninstallDisplayIcon={app}\versions\{#AppVer}\{#MachineName}.exe
SetupIconFile={#IconFile}
OutputBaseFilename={#OutputName}
Compression=lzma2
SolidCompression=yes

[Tasks]
Name: "desktopicon"; Description: "{cm:CreateDesktopIcon}"; Flags: unchecked

[Files]
Source: "{#AppFile}"; DestDir: "{app}\versions\{#AppVer}"; Flags: ignoreversion
Source: "{#VersionFile}"; DestDir: "{app}"; DestName: "current.txt"; Flags: ignoreversion
Source: "..\..\LICENSE"; DestDir: "{app}"; DestName: "LICENSE-MIT.txt"
Source: "..\..\LICENSE-GPL"; DestDir: "{app}"; DestName: "LICENSE-GPL.txt"
Source: "..\..\assets\icons\explorer-icons\LICENSE"; DestDir: "{app}"; DestName: "LICENSE-Lynx-Theme-Pro.txt"

[Icons]
Name: "{userprograms}\{#DisplayName}"; Filename: "{app}\versions\{#AppVer}\{#MachineName}.exe"; WorkingDir: "{app}"
Name: "{userdesktop}\{#DisplayName}"; Filename: "{app}\versions\{#AppVer}\{#MachineName}.exe"; WorkingDir: "{app}"; Tasks: desktopicon

[Run]
Filename: "{app}\versions\{#AppVer}\{#MachineName}.exe"; WorkingDir: "{app}"; Description: "{cm:LaunchProgram,{#DisplayName}}"; Flags: nowait postinstall skipifsilent
