#ifndef SourceDir
  #error SourceDir must point at the prepared portable directory
#endif
#ifndef BohcaVersion
  #define BohcaVersion "0.4.2-alpha"
#endif
#ifndef BohcaNumericVersion
  #define BohcaNumericVersion "0.4.2"
#endif
[Setup]
AppId={{79C226E3-0CC1-47D7-A7AF-DB3DF9728D06}
AppName=BOHCA Launcher
AppVersion={#BohcaVersion}
VersionInfoVersion={#BohcaNumericVersion}
MinVersion=10.0
AppPublisher=BOHCA contributors
DefaultDirName={localappdata}\Programs\BOHCA
DefaultGroupName=BOHCA Launcher
PrivilegesRequired=lowest
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
OutputDir=..\..\dist
OutputBaseFilename=BOHCA-{#BohcaVersion}-windows-x64-setup
Compression=lzma2
SolidCompression=yes
WizardStyle=modern
UninstallDisplayIcon={app}\bohca.exe
CloseApplications=yes
DisableProgramGroupPage=yes
[Files]
Source: "{#SourceDir}\*"; DestDir: "{app}"; Flags: ignoreversion recursesubdirs createallsubdirs
[Icons]
Name: "{group}\BOHCA Launcher"; Filename: "{app}\bohca.exe"
[Run]
Filename: "{app}\bohca.exe"; Description: "Launch BOHCA"; Flags: nowait postinstall skipifsilent

[Code]
function InitializeSetup(): Boolean;
begin
  Result := FileExists(ExpandConstant('{sys}\vcruntime140.dll'));
  if not Result then
    MsgBox('Microsoft Visual C++ v14 Redistributable (x64) is required. Install the official Microsoft package and run BOHCA setup again: https://learn.microsoft.com/cpp/windows/latest-supported-vc-redist', mbError, MB_OK);
end;
