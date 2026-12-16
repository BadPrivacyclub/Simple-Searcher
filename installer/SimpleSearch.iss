; Inno Setup script of the Simple Search installer.
; Build: ISCC /DAppVersion=1.1.0 installer\SimpleSearch.iss
; The release exe has to be built first: cargo build --release -p simple-search

#ifndef AppVersion
  #define AppVersion "0.0.0"
#endif
#ifndef SourceExe
  #define SourceExe "..\target\release\simple-search.exe"
#endif

#define AppName "Simple Search"
#define AppExe "SimpleSearch.exe"
#define RepoUrl "https://github.com/BadPrivacyclub/Simple-Searcher"
#define RunKey "Software\Microsoft\Windows\CurrentVersion\Run"

[Setup]
; The id ties upgrades and the uninstaller to one installation, it never changes.
AppId={{FD5749ED-1E65-48F7-86E0-3B62D59177F7}
AppName={#AppName}
AppVersion={#AppVersion}
AppVerName={#AppName} {#AppVersion}
AppPublisher=BadPrivacyclub
AppPublisherURL={#RepoUrl}
AppSupportURL={#RepoUrl}/issues
AppUpdatesURL={#RepoUrl}/releases
VersionInfoVersion={#AppVersion}
VersionInfoProductName={#AppName}
VersionInfoDescription={#AppName} Setup
; Installs for the current user without administrator rights by default. The dialog
; on the first page offers an installation for all users instead.
PrivilegesRequired=lowest
PrivilegesRequiredOverridesAllowed=dialog
DefaultDirName={autopf}\{#AppName}
DisableProgramGroupPage=yes
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
MinVersion=10.0
LicenseFile=..\LICENSE
SetupIconFile=..\crates\app\res\app.ico
UninstallDisplayIcon={app}\{#AppExe}
UninstallDisplayName={#AppName}
WizardStyle=modern
; Rendered from wizard.svg and the app icon by `cargo run -p icon-gen`. Setup picks
; the size that fits the display scale.
WizardImageFile=wizard-100.png,wizard-125.png,wizard-150.png,wizard-200.png
WizardSmallImageFile=wizard-small-100.png,wizard-small-125.png,wizard-small-150.png,wizard-small-200.png
ShowLanguageDialog=auto
; The running app is stopped by PrepareToInstall, Restart Manager is not needed.
CloseApplications=no
Compression=lzma2/max
SolidCompression=yes
OutputDir=..\target\installer
OutputBaseFilename=SimpleSearch-{#AppVersion}-setup

[Languages]
Name: "ru"; MessagesFile: "compiler:Languages\Russian.isl"
Name: "en"; MessagesFile: "compiler:Default.isl"

[CustomMessages]
ru.StartupGroup=Автозапуск:
en.StartupGroup=Startup:
ru.AutostartTask=Запускать Simple Search при входе в Windows
en.AutostartTask=Start Simple Search when I sign in to Windows
ru.LaunchNow=Запустить Simple Search
en.LaunchNow=Start Simple Search

[Tasks]
Name: "autostart"; Description: "{cm:AutostartTask}"; GroupDescription: "{cm:StartupGroup}"
Name: "desktopicon"; Description: "{cm:CreateDesktopIcon}"; GroupDescription: "{cm:AdditionalIcons}"; Flags: unchecked

[Files]
Source: "{#SourceExe}"; DestDir: "{app}"; DestName: "{#AppExe}"; Flags: ignoreversion
Source: "..\LICENSE"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\README.md"; DestDir: "{app}"; Flags: ignoreversion

[Icons]
Name: "{autoprograms}\{#AppName}"; Filename: "{app}\{#AppExe}"
Name: "{autodesktop}\{#AppName}"; Filename: "{app}\{#AppExe}"; Tasks: desktopicon

[Registry]
; HKA is HKCU for a per-user installation and HKLM for an installation for all users.
Root: HKA; Subkey: "{#RunKey}"; ValueType: string; ValueName: "{#AppName}"; ValueData: """{app}\{#AppExe}"""; Flags: uninsdeletevalue; Tasks: autostart

[Run]
Filename: "{app}\{#AppExe}"; Description: "{cm:LaunchNow}"; Flags: nowait postinstall skipifsilent

[UninstallRun]
Filename: "{sys}\taskkill.exe"; Parameters: "/F /IM {#AppExe}"; Flags: runhidden; RunOnceId: "StopApp"

[UninstallDelete]
; Open history of the user who uninstalls.
Type: filesandordirs; Name: "{localappdata}\SimpleSearch"

[Code]
{ An upgrade replaces the exe, so a running copy is stopped first. }
function PrepareToInstall(var NeedsRestart: Boolean): String;
var
  ResultCode: Integer;
begin
  Exec(ExpandConstant('{sys}\taskkill.exe'), '/F /IM {#AppExe}', '', SW_HIDE,
    ewWaitUntilTerminated, ResultCode);
  Result := '';
end;

{ An upgrade with the autostart box cleared removes the value an earlier
  installation wrote. }
procedure CurStepChanged(CurStep: TSetupStep);
begin
  if (CurStep = ssPostInstall) and not WizardIsTaskSelected('autostart') then
    RegDeleteValue(HKA, '{#RunKey}', '{#AppName}');
end;
