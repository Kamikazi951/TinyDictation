; Built by .github/workflows/release.yml:  ISCC /DVersion=0.1.0 installer\TinyDictation.iss
#ifndef Version
  #define Version "0.0.0"
#endif
[Setup]
AppId={{3E0B7C52-9A44-4F0E-8D6B-5C1F2A7D9B13}
AppName=TinyDictation
AppVersion={#Version}
AppPublisher=Kamikazi951
AppPublisherURL=https://github.com/Kamikazi951/TinyDictation
; Only for this user, so Windows never asks for administrator rights.
PrivilegesRequired=lowest
DefaultDirName={localappdata}\Programs\TinyDictation
DisableDirPage=yes
DisableProgramGroupPage=yes
DisableReadyPage=yes
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
MinVersion=10.0.19041
OutputDir=..\target\installer
OutputBaseFilename=TinyDictation-Setup
SetupIconFile=..\windows\assets\icon.ico
UninstallDisplayIcon={app}\TinyDictation.exe
WizardImageFile=side-1.bmp,side-2.bmp
WizardSmallImageFile=corner-1.bmp,corner-2.bmp
Compression=lzma2/max
SolidCompression=yes
WizardStyle=modern
; TinyDictation closes itself when asked with --quit (see below).
CloseApplications=no
; The program has its own switch for this, so the registry says what the user wants now, not the last installation.
UsePreviousTasks=no

[Tasks]
Name: startup; Description: "Start with Windows, quietly beside the clock (recommended)"; Check: not SwitchedOff
Name: startagain; Description: "Start with Windows, quietly beside the clock"; Flags: unchecked; Check: SwitchedOff
Name: desktop; Description: "Put an icon on the desktop"; Flags: unchecked

[Files]
Source: "..\target\release\tinydictation.exe"; DestDir: "{app}"; DestName: "TinyDictation.exe"; Flags: ignoreversion
Source: "..\LICENSE"; DestDir: "{app}"; DestName: "LICENSE.txt"; Flags: ignoreversion
Source: "..\THIRD-PARTY.md"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\THIRD-PARTY-LICENSES.txt"; DestDir: "{app}"; Flags: ignoreversion

[Icons]
Name: "{userprograms}\TinyDictation"; Filename: "{app}\TinyDictation.exe"
Name: "{userdesktop}\TinyDictation"; Filename: "{app}\TinyDictation.exe"; Tasks: desktop

[Registry]
Root: HKCU; Subkey: "Software\Microsoft\Windows\CurrentVersion\Run"; ValueType: string; ValueName: "TinyDictation"; ValueData: """{app}\TinyDictation.exe"" --hidden"; Tasks: startup or startagain

[Run]
Filename: "{app}\TinyDictation.exe"; Description: "Open TinyDictation"; Flags: nowait postinstall skipifsilent
; The program updates itself with /SILENT /RELAUNCH=1 and expects to be opened again.
Filename: "{app}\TinyDictation.exe"; Flags: nowait; Check: Relaunch

; The languages can be downloaded again; the settings stay.
[UninstallDelete]
Type: filesandordirs; Name: "{localappdata}\TinyDictation\models"
Type: dirifempty; Name: "{localappdata}\TinyDictation"

[Code]
const
  Run = 'Software\Microsoft\Windows\CurrentVersion\Run';
var
  Closed, Done: Boolean;

function Relaunch(): Boolean;
begin
  Result := ExpandConstant('{param:RELAUNCH|}') <> '';
end;

{ Installed before or updating itself, from any folder, and the user switched "Start with Windows" off since. }
function SwitchedOff(): Boolean;
begin
  Result := (Relaunch() or FileExists(ExpandConstant('{localappdata}\Programs\TinyDictation\TinyDictation.exe'))) and not RegValueExists(HKCU, Run, 'TinyDictation');
end;

{ False when the running copy did not close, wherever it was started from. }
function QuitRunningCopy(Exe: String): Boolean;
var
  Code: Integer;
begin
  Result := Exec(Exe, '--quit', '', SW_HIDE, ewWaitUntilTerminated, Code) and (Code = 0);
end;

function PrepareToInstall(var NeedsRestart: Boolean): String;
begin
  Result := '';
  ExtractTemporaryFile('tinydictation.exe');
  if not QuitRunningCopy(ExpandConstant('{tmp}\tinydictation.exe')) then
    Result := 'TinyDictation is still open. Right-click its icon beside the clock, choose Quit, and try again.'
  else
    Closed := True;
end;

{ An update that fails half way must not leave the user without the program. }
procedure DeinitializeSetup();
var
  Code: Integer;
begin
  if Closed and not Done and Relaunch() then
    Exec(ExpandConstant('{localappdata}\Programs\TinyDictation\TinyDictation.exe'), '', '', SW_SHOWNORMAL, ewNoWait, Code);
end;

procedure CurStepChanged(CurStep: TSetupStep);
begin
  if CurStep = ssPostInstall then
    Done := True;
  if (CurStep = ssPostInstall) and not WizardIsTaskSelected('startup or startagain') then
    RegDeleteValue(HKCU, Run, 'TinyDictation');
end;

function InitializeUninstall(): Boolean;
var
  Exe: String;
begin
  Exe := ExpandConstant('{app}\TinyDictation.exe');
  Result := not FileExists(Exe) or QuitRunningCopy(Exe);
  if not Result then
    SuppressibleMsgBox('TinyDictation is still open. Right-click its icon beside the clock, choose Quit, and try again.', mbError, MB_OK, IDOK);
end;

procedure CurUninstallStepChanged(CurUninstallStep: TUninstallStep);
begin
  if CurUninstallStep = usUninstall then
  begin
    { The switch inside the program may have written this, not only the installer. }
    RegDeleteValue(HKCU, Run, 'TinyDictation');
    { Where Windows notes that the user switched it off in Task Manager; it would block a later installation. }
    RegDeleteValue(HKCU, 'Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\Run', 'TinyDictation');
  end;
end;
