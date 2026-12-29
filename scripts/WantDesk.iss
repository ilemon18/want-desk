[Setup]
AppId=io.netpilot.desktop
AppName=WantDesk
AppVersion={#AppVer}
DefaultDirName={localappdata}\Programs\WantDesk
DefaultGroupName=WantDesk
PrivilegesRequired=lowest
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
OutputDir=..\release
OutputBaseFilename=WantDesk-Setup
SetupIconFile=..\icons\icon.ico
Compression=lzma2
UninstallDisplayIcon={app}\WantDesk.exe
UsePreviousGroup=no
[InstallDelete]
Type: files; Name: "{app}\Desk-On-LAN.exe"
Type: files; Name: "{app}\desk-on-lan-mcp.exe"
Type: files; Name: "{app}\dol.exe"
Type: files; Name: "{userprograms}\Desk-On-LAN\Desk-On-LAN.lnk"
Type: dirifempty; Name: "{userprograms}\Desk-On-LAN"
[Files]
Source: "..\target\browser\node.exe"; DestDir: "{app}"
Source: "..\target\browser\driver\*"; DestDir: "{app}\driver"; Flags: recursesubdirs
Source: "..\target\cua\cua-driver.exe"; DestDir: "{app}"
Source: "..\target\cua\cua-driver-uia.exe"; DestDir: "{app}"
Source: "CUA-LICENSE.txt"; DestDir: "{app}"
Source: "..\target\release\wantdesk.exe"; DestDir: "{app}"; DestName: "WantDesk.exe"
Source: "..\target\release\wantdesk-cli.exe"; DestDir: "{app}"
Source: "..\target\release\wantdesk-mcp.exe"; DestDir: "{app}"
[Icons]
Name: "{group}\WantDesk"; Filename: "{app}\WantDesk.exe"
[Run]
Filename: "{app}\WantDesk.exe"; Description: "Launch WantDesk"; Flags: postinstall nowait skipifsilent
