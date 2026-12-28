; Installs BOHCA for the current user, without administrator rights.
; Built by scripts\package-windows.ps1, which passes the values below.
#ifndef SourceDir
  #error SourceDir must point at the prepared program folder
#endif
#ifndef OutputDir
  #error OutputDir must point at the folder for the finished installer
#endif
#ifndef BohcaVersion
  #error BohcaVersion is missing
#endif
#ifndef BohcaNumericVersion
  #error BohcaNumericVersion is missing
#endif
#ifndef SetupIcon
  #error SetupIcon must point at bohca.ico
#endif
; scripts\test-installer.ps1 uses another identity, so that it never touches a real BOHCA.
#ifndef AppIdentity
  #define AppIdentity "{79C226E3-0CC1-47D7-A7AF-DB3DF9728D06}"
#endif
#ifndef AppTitle
  #define AppTitle "BOHCA Launcher"
#endif

[Setup]
AppId={{#AppIdentity}
AppName={#AppTitle}
AppVersion={#BohcaVersion}
AppVerName={#AppTitle} {#BohcaVersion}
AppPublisher=BOHCA contributors
AppPublisherURL=https://github.com/f0rknturkoglu/BOHCALauncher
VersionInfoVersion={#BohcaNumericVersion}
; Windows 10 1809. GPUI draws its window through functions that older versions lack.
MinVersion=10.0.17763
DefaultDirName={localappdata}\Programs\BOHCA
PrivilegesRequired=lowest
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
OutputDir={#OutputDir}
OutputBaseFilename=BOHCA-{#BohcaVersion}-windows-x64-setup
SetupIconFile={#SetupIcon}
UninstallDisplayIcon={app}\bohca.exe
Compression=lzma2
SolidCompression=yes
WizardStyle=modern
DisableProgramGroupPage=yes
CloseApplications=yes
RestartApplications=no

[Languages]
Name: "en"; MessagesFile: "compiler:Default.isl"
Name: "tr"; MessagesFile: "compiler:Languages\Turkish.isl"

[Messages]
en.ConfirmUninstall=Remove %1 from this PC?%n%nYour library, artwork and backups stay in AppData\Local\BOHCA. Delete that folder yourself if you no longer need it.
tr.ConfirmUninstall=%1 bu bilgisayardan kaldırılsın mı?%n%nKitaplığın, görsellerin ve yedeklerin AppData\Local\BOHCA klasöründe kalır. Artık gerekmiyorsa o klasörü kendin silebilirsin.

[Tasks]
Name: "desktopicon"; Description: "{cm:CreateDesktopIcon}"; Flags: unchecked

[Files]
Source: "{#SourceDir}\*"; DestDir: "{app}"; Excludes: "portable.txt"; Flags: ignoreversion recursesubdirs createallsubdirs

[Icons]
Name: "{autoprograms}\{#AppTitle}"; Filename: "{app}\bohca.exe"
Name: "{autodesktop}\{#AppTitle}"; Filename: "{app}\bohca.exe"; Tasks: desktopicon

[Run]
Filename: "{app}\bohca.exe"; Description: "{cm:LaunchProgram,{#AppTitle}}"; Flags: nowait postinstall skipifsilent
; When BOHCA updates itself, there is no last page with the box above.
Filename: "{app}\bohca.exe"; Parameters: "{code:LibraryParameters}"; Flags: nowait; Check: StartedByBohca

[Code]
const
  StartupList = 'Software\Microsoft\Windows\CurrentVersion\Run';
  StartupName = 'BOHCA Launcher';

// BOHCA often runs with only its tray icon, where Windows cannot close it for us.
// Older versions do not know --quit; for them Setup asks to close the program.
procedure QuitInstalledBohca;
var
  Code: Integer;
begin
  if FileExists(ExpandConstant('{app}\bohca.exe')) then
    Exec(ExpandConstant('{app}\bohca.exe'), '--quit', '', SW_HIDE, ewWaitUntilTerminated, Code);
end;

function StartedByBohca: Boolean;
begin
  Result := WizardSilent and (ExpandConstant('{param:STARTBOHCA|0}') = '1');
end;

function LibraryParameters(Param: String): String;
begin
  Result := ExpandConstant('{param:LIBRARY|}');
  if Result <> '' then
    Result := '--data-dir "' + Result + '"';
end;

function PrepareToInstall(var NeedsRestart: Boolean): String;
begin
  QuitInstalledBohca;
  Result := '';
end;

// "Start with Windows" is set by BOHCA itself, so Setup has to clean it up.
// Another copy of BOHCA may have written it, and then it stays.
procedure RemoveFromStartup;
var
  Command: String;
begin
  if RegQueryStringValue(HKCU, StartupList, StartupName, Command) then
    if Pos(Lowercase('"' + ExpandConstant('{app}\bohca.exe') + '"'), Lowercase(Command)) = 1 then
      RegDeleteValue(HKCU, StartupList, StartupName);
end;

procedure CurUninstallStepChanged(Step: TUninstallStep);
begin
  if Step = usUninstall then
  begin
    QuitInstalledBohca;
    RemoveFromStartup;
  end;
end;
