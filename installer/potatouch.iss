#define MyAppVersion "0.1.0"

[Setup]
AppId={{2F6C1B7A-3E4D-4A9B-8C5F-6D1E2A7B9C3D}
AppName=potatouch
AppVersion={#MyAppVersion}
AppPublisher=potatouch contributors
DefaultDirName={localappdata}\Programs\potatouch
DisableProgramGroupPage=yes
PrivilegesRequired=lowest
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
Compression=lzma2/max
SolidCompression=yes
OutputDir=..\dist
OutputBaseFilename=potatouch-setup-{#MyAppVersion}
WizardStyle=modern
UninstallDisplayIcon={app}\potatouch.exe

[Languages]
Name: "japanese"; MessagesFile: "compiler:Languages\Japanese.isl"
Name: "english"; MessagesFile: "compiler:Default.isl"

[CustomMessages]
japanese.StartupTask=Windows の起動時に potatouch を自動起動する
english.StartupTask=Start potatouch when Windows starts

[Tasks]
Name: "startup"; Description: "{cm:StartupTask}"

[Files]
Source: "..\target\release\potatouch.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\README.md"; DestDir: "{app}"

[Icons]
Name: "{autoprograms}\potatouch"; Filename: "{app}\potatouch.exe"

[Registry]
Root: HKCU; Subkey: "Software\Microsoft\Windows\CurrentVersion\Run"; ValueType: string; ValueName: "potatouch"; ValueData: """{app}\potatouch.exe"""; Flags: uninsdeletevalue; Tasks: startup
; The app's own setting can add the value later, so uninstall removes it either way.
Root: HKCU; Subkey: "Software\Microsoft\Windows\CurrentVersion\Run"; ValueType: none; ValueName: "potatouch"; Flags: uninsdeletevalue

[Run]
Filename: "{app}\potatouch.exe"; Description: "{cm:LaunchProgram,potatouch}"; Flags: nowait postinstall skipifsilent

[Code]
function KillPotatouch(): Boolean;
var
  ResultCode: Integer;
begin
  Result := Exec('taskkill.exe', '/IM potatouch.exe /F', '', SW_HIDE, ewWaitUntilTerminated, ResultCode);
end;

function PrepareToInstall(var NeedsRestart: Boolean): String;
begin
  KillPotatouch;
  Result := '';
end;

function InitializeUninstall(): Boolean;
begin
  KillPotatouch;
  Result := True;
end;
