; Makes talk-it-done-desktop-setup.exe with Inno Setup 6: ISCC /DVersion=0.2.0 scripts\setup.iss
; For this user only, without admin rights. No program is ever closed by its name: Setup asks our own window to quit and
; waits until our own sign is gone.
#ifndef Version
  #define Version "0.0.0"
#endif
#define Name "Talk It Done Desktop"
; These three names are in src/win/tray.rs.
#define Window "TalkItDoneTray"
#define NoStart "Talk It Done Desktop can''t start"
#define Running "talk-it-done-desktop-running"

[Setup]
AppId={{23FB379C-225B-4A9D-B096-59A05ECAAC07}
AppName={#Name}
AppVersion={#Version}
DefaultDirName={localappdata}\Programs\{#Name}
DisableDirPage=yes
DisableProgramGroupPage=yes
PrivilegesRequired=lowest
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
MinVersion=10.0.22000
CloseApplications=no
OutputDir=..\out
OutputBaseFilename=talk-it-done-desktop-setup
UninstallDisplayIcon={app}\talk-it-done-desktop.exe
WizardStyle=modern

[Files]
Source: "..\target\release\talk-it-done-desktop.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\target\release\talk-it-done-desktop-stop.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "get-voice.ps1"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\LICENSE"; DestDir: "{app}"; DestName: "LICENSE.txt"; Flags: ignoreversion
Source: "..\LICENSE-DRAWINGS.md"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\docs\third-party.txt"; DestDir: "{app}"; Flags: ignoreversion

[Icons]
Name: "{autoprograms}\{#Name}"; Filename: "{app}\talk-it-done-desktop.exe"

[Run]
Filename: "{app}\talk-it-done-desktop.exe"; Description: "Start Talk It Done Desktop now"; Flags: nowait postinstall skipifsilent

; His settings stay. The voice pack was not put there by [Files], so it has to be named.
[UninstallDelete]
Type: filesandordirs; Name: "{app}\voice"

[Code]
{ Asks a running copy to quit, and waits until it is really gone. }
function QuitTheApp: Boolean;
var
  Tray, Told: HWND;
  N: Integer;
begin
  { A copy that could not start still shows why. Until that is closed, Windows can't replace the program. }
  for N := 1 to 20 do begin
    Told := FindWindowByWindowName('{#NoStart}');
    if Told = 0 then
      break;
    PostMessage(Told, 16 { WM_CLOSE }, 0, 0);
    Sleep(200);
  end;
  Tray := FindWindowByClassName('{#Window}');
  if Tray <> 0 then
    PostMessage(Tray, 16 { WM_CLOSE }, 0, 0);
  for N := 1 to 100 do
    if CheckForMutexes('{#Running}') then
      Sleep(100);
  Result := not CheckForMutexes('{#Running}');
  { The stop program ends a moment after the app. }
  if Tray <> 0 then
    Sleep(700);
end;

const
  StillRuns = 'Talk It Done Desktop is still running. Quit it from its icon by the clock, then try again.';

function PrepareToInstall(var NeedsRestart: Boolean): String;
begin
  if not QuitTheApp then
    Result := StillRuns;
end;

function InitializeUninstall: Boolean;
begin
  Result := QuitTheApp;
  if not Result then
    SuppressibleMsgBox(StillRuns, mbError, MB_OK, IDOK);
end;

function UpdateReadyMemo(Space, NewLine, MemoUserInfoInfo, MemoDirInfo, MemoTypeInfo, MemoComponentsInfo, MemoGroupInfo, MemoTasksInfo: String): String;
begin
  Result := MemoDirInfo + NewLine + NewLine + 'What Line Rachel needs to hear and to speak is fetched from the internet: about 230 MB. It can take some minutes.';
end;

procedure CurStepChanged(CurStep: TSetupStep);
var
  Code: Integer;
  Ran: Boolean;
begin
  if CurStep = ssPostInstall then begin
    WizardForm.StatusLabel.Caption := 'Fetching speech, about 230 MB. This can take some minutes.';
    Ran := Exec(ExpandConstant('{sys}\WindowsPowerShell\v1.0\powershell.exe'), '-NoProfile -ExecutionPolicy Bypass -File "' + ExpandConstant('{app}\get-voice.ps1') + '"', '', SW_HIDE, ewWaitUntilTerminated, Code);
    if not Ran or (Code <> 0) then
      SuppressibleMsgBox('Talk It Done Desktop is installed, but speech is missing: it could not be fetched. You can type to it. To get speech, run this setup again.', mbInformation, MB_OK, IDOK);
  end;
end;
