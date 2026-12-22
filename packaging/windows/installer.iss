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
DisableProgramGroupPage=yes
UninstallDisplayIcon={app}\{#MachineName}.exe
SetupIconFile={#IconFile}
OutputBaseFilename={#OutputName}
Compression=lzma2
SolidCompression=yes

[Files]
Source: "{#AppFile}"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\..\LICENSE"; DestDir: "{app}"; DestName: "LICENSE-MIT.txt"
Source: "..\..\LICENSE-GPL"; DestDir: "{app}"; DestName: "LICENSE-GPL.txt"

[Icons]
Name: "{userprograms}\{#DisplayName}"; Filename: "{app}\{#MachineName}.exe"; WorkingDir: "{app}"
