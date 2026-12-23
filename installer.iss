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
; A clean exit brings the Windows taskbar back.
Filename: "{app}\winperch.exe"; Parameters: "--quit"; RunOnceId: "StopApp"
Filename: "{app}\winperch.exe"; Parameters: "--withdraw-defaults"; RunOnceId: "WithdrawDefaults"

[Code]
// On update the running copy is closed cleanly first.
function PrepareToInstall(var NeedsRestart: Boolean): String;
var
  Code: Integer;
begin
  if FileExists(ExpandConstant('{app}\winperch.exe')) then
    Exec(ExpandConstant('{app}\winperch.exe'), '--quit', '', SW_HIDE, ewWaitUntilTerminated, Code);
  Result := '';
end;
