; Not built directly: scripts\package.ps1 builds it (and passes the version and source folder).
#ifndef AppVersion
  #error AppVersion not given: use scripts\package.ps1
#endif

[Setup]
AppId={{7B0E5C1A-9D43-4F6E-8A27-5E1C6D90A3F4}
AppName=WinPerch
AppVersion={#AppVersion}
AppPublisher=Nitoeus
AppPublisherURL=https://github.com/Nitoeus/WinPerch
DefaultDirName={autopf}\WinPerch
; Installs for the current user only, needs no administrator rights.
PrivilegesRequired=lowest
DisableProgramGroupPage=yes
OutputDir=releases
OutputBaseFilename=WinPerch-{#AppVersion}-Setup
SetupIconFile=assets\icon.ico
UninstallDisplayIcon={app}\winperch.exe
Compression=lzma2
SolidCompression=yes
WizardStyle=modern
MinVersion=10.0.22000
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
CloseApplications=no

[Languages]
Name: "turkish"; MessagesFile: "compiler:Languages\Turkish.isl"
Name: "english"; MessagesFile: "compiler:Default.isl"

[CustomMessages]
turkish.AutoStart=Windows ile başlat
english.AutoStart=Start with Windows
turkish.StillOpen=WinPerch'te kaydedilmemiş bir iş açık. Kaydedin ya da kapatın, sonra yeniden deneyin.
english.StillOpen=Something unsaved is still open in WinPerch. Save or close it, then try again.

[Tasks]
Name: "autostart"; Description: "{cm:AutoStart}"
Name: "desktopicon"; Description: "{cm:CreateDesktopIcon}"; GroupDescription: "{cm:AdditionalIcons}"; Flags: unchecked

[Files]
Source: "{#SourceDir}\*"; DestDir: "{app}"; Flags: ignoreversion

[Icons]
Name: "{autoprograms}\WinPerch"; Filename: "{app}\winperch.exe"
Name: "{autodesktop}\WinPerch"; Filename: "{app}\winperch.exe"; Tasks: desktopicon

[Registry]
Root: HKCU; Subkey: "Software\Microsoft\Windows\CurrentVersion\Run"; ValueType: string; ValueName: "WinPerch"; ValueData: """{app}\winperch.exe"""; Tasks: autostart
; Removed on uninstall even if it was turned on from the program's menu.
Root: HKCU; Subkey: "Software\Microsoft\Windows\CurrentVersion\Run"; ValueType: none; ValueName: "WinPerch"; Flags: uninsdeletevalue

[Run]
; Puts the WinPerch programs on Windows' lists of default apps; the defaults stay as they are.
Filename: "{app}\winperch.exe"; Parameters: "--offer-defaults"; Flags: runhidden
Filename: "{app}\winperch.exe"; Description: "{cm:LaunchProgram,WinPerch}"; Flags: nowait postinstall skipifsilent
; After an update from inside the program (/SILENT) it opens again.
Filename: "{app}\winperch.exe"; Flags: nowait skipifnotsilent

[UninstallRun]
Filename: "{app}\winperch.exe"; Parameters: "--withdraw-defaults"; RunOnceId: "WithdrawDefaults"

[Code]
// Closes the running copy cleanly. False if something unsaved stays open: then WinPerch stays open too.
function Closed(Exe: String): Boolean;
var
  Code: Integer;
begin
  Result := not Exec(Exe, '--quit', '', SW_HIDE, ewWaitUntilTerminated, Code) or (Code = 0);
end;

// On update the new program closes the old one: before 1.4.0 it did not wait for what is unsaved.
function PrepareToInstall(var NeedsRestart: Boolean): String;
begin
  Result := '';
  if FileExists(ExpandConstant('{app}\winperch.exe')) then
  begin
    ExtractTemporaryFile('winperch.exe');
    if not Closed(ExpandConstant('{tmp}\winperch.exe')) then
      Result := CustomMessage('StillOpen');
  end;
end;

// A clean exit brings the Windows taskbar back. While something unsaved is open nothing is removed.
procedure CurUninstallStepChanged(CurUninstallStep: TUninstallStep);
begin
  if CurUninstallStep = usUninstall then
    if not Closed(ExpandConstant('{app}\winperch.exe')) then
    begin
      SuppressibleMsgBox(CustomMessage('StillOpen'), mbError, MB_OK, IDOK);
      Abort;
    end;
end;
