#define MyAppVersion "0.2.0"

[Setup]
AppId={{2F6C1B7A-3E4D-4A9B-8C5F-6D1E2A7B9C3D}
AppName=potatouch
AppVersion={#MyAppVersion}
AppPublisher=potatouch contributors
DefaultDirName={autopf}\potatouch
DisableProgramGroupPage=yes
; The input method DLL is registered for the whole machine, which needs administrator rights.
PrivilegesRequired=admin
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
; The input method (TSF text service). Apps keep it loaded, so a locked file is replaced at the next restart.
Source: "..\target\release\potatouch_tip.dll"; DestDir: "{app}\tip\x64"; Flags: ignoreversion regserver restartreplace uninsrestartdelete 64bit
Source: "..\target\i686-pc-windows-msvc\release\potatouch_tip.dll"; DestDir: "{app}\tip\x86"; Flags: ignoreversion regserver restartreplace uninsrestartdelete 32bit

[Icons]
Name: "{autoprograms}\potatouch"; Filename: "{app}\potatouch.exe"

[Registry]
Root: HKCU; Subkey: "Software\Microsoft\Windows\CurrentVersion\Run"; ValueType: string; ValueName: "potatouch"; ValueData: """{app}\potatouch.exe"""; Flags: uninsdeletevalue; Tasks: startup
; The app's own setting can add the value later, so uninstall removes it either way.
Root: HKCU; Subkey: "Software\Microsoft\Windows\CurrentVersion\Run"; ValueType: none; ValueName: "potatouch"; Flags: uninsdeletevalue

[Run]
Filename: "{app}\potatouch.exe"; Description: "{cm:LaunchProgram,potatouch}"; Flags: nowait postinstall skipifsilent

[Code]
const
  // Japanese, the text service's CLSID and its profile GUID (tip/src/lib.rs).
  InputProfile = '0x0411:{C298189E-FED7-4EC4-AB29-FE0C3AA3294E}{E41017F2-018B-4117-92E6-592904C0BD2C};';
  ILOT_UNINSTALL = $00000001;
  // Versions up to 0.2.0 were installed per user.
  PerUserUninstallKey = 'Software\Microsoft\Windows\CurrentVersion\Uninstall\{2F6C1B7A-3E4D-4A9B-8C5F-6D1E2A7B9C3D}_is1';

function InstallLayoutOrTip(psz: String; dwFlags: DWORD): BOOL;
  external 'InstallLayoutOrTip@input.dll stdcall delayload';

function KillPotatouch(): Boolean;
var
  ResultCode: Integer;
begin
  Result := Exec('taskkill.exe', '/IM potatouch.exe /F', '', SW_HIDE, ewWaitUntilTerminated, ResultCode);
end;

procedure RemovePerUserInstall;
var
  Uninstaller: String;
  ResultCode: Integer;
begin
  if RegQueryStringValue(HKCU, PerUserUninstallKey, 'UninstallString', Uninstaller) then
    Exec(RemoveQuotes(Uninstaller), '/VERYSILENT /SUPPRESSMSGBOXES /NORESTART', '', SW_HIDE, ewWaitUntilTerminated, ResultCode);
end;

function PrepareToInstall(var NeedsRestart: Boolean): String;
begin
  KillPotatouch;
  RemovePerUserInstall;
  Result := '';
end;

procedure CurStepChanged(CurStep: TSetupStep);
begin
  // Add potatouch to this user's input methods, next to the other Japanese ones.
  if CurStep = ssPostInstall then
    if not InstallLayoutOrTip(InputProfile, 0) then
      Log('InstallLayoutOrTip failed');
end;

procedure CurUninstallStepChanged(CurUninstallStep: TUninstallStep);
begin
  if CurUninstallStep = usUninstall then
    InstallLayoutOrTip(InputProfile, ILOT_UNINSTALL);
end;

function InitializeUninstall(): Boolean;
begin
  KillPotatouch;
  Result := True;
end;
