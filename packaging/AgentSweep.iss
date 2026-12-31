; Inno Setup 6 template. Run bundle.py first in a standard release build.
#ifndef PackageRoot
  #define PackageRoot "..\target\portable"
#endif
; Use the workspace version from Cargo.toml.
#ifndef AppVersion
  #error Pass /DAppVersion=x.y.z
#endif
[Setup]
AppId=AgentSweep.Inventory
AppName=AgentSweep
AppVersion={#AppVersion}
DefaultDirName={localappdata}\Programs\AgentSweep
PrivilegesRequired=lowest
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
DisableProgramGroupPage=yes
OutputBaseFilename=AgentSweep-{#AppVersion}-Setup
SetupIconFile=..\crates\desktop\ui\icon.ico
UninstallDisplayIcon={app}\AgentSweep.exe
Compression=lzma2
SolidCompression=yes
[Languages]
Name: "pt"; MessagesFile: "compiler:Languages\BrazilianPortuguese.isl"
Name: "en"; MessagesFile: "compiler:Default.isl"
[Files]
Source: "{#PackageRoot}\*"; DestDir: "{app}"; Flags: ignoreversion recursesubdirs
[Icons]
Name: "{autoprograms}\AgentSweep"; Filename: "{app}\AgentSweep.exe"
