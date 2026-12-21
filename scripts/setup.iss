#ifndef AppVersion
  #error Pass /DAppVersion=<version> via package.ps1
#endif

[Setup]
AppId={{28A847F4-0D09-4EBE-8A99-BDCF81B0451F}
AppName=DeyeMonitor
AppVersion={#AppVersion}
VersionInfoVersion={#AppVersion}
VersionInfoDescription=DeyeMonitor Setup
DefaultDirName={localappdata}\Programs\DeyeMonitor
PrivilegesRequired=lowest
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
DisableProgramGroupPage=yes
UninstallDisplayIcon={app}\DeyeMonitor.exe
WizardStyle=modern
SetupIconFile=..\assets\DeyeMonitor.ico
OutputDir=..\release
OutputBaseFilename=DeyeMonitor-Setup
Compression=lzma2
SolidCompression=yes
RestartApplications=no

[Languages]
Name: "en"; MessagesFile: "compiler:Default.isl"
Name: "ru"; MessagesFile: "compiler:Languages\Russian.isl"

[Tasks]
Name: "desktopicon"; Description: "{cm:CreateDesktopIcon}"; GroupDescription: "{cm:AdditionalIcons}"; Flags: unchecked

[Files]
Source: "..\release\DeyeMonitor.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\release\DeyeMonitor.ico"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\release\README.md"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\release\DEYE_INTEGRATION.md"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\release\docs\APPEARANCE.md"; DestDir: "{app}\docs"; Flags: ignoreversion
Source: "..\release\THIRD-PARTY-NOTICES.txt"; DestDir: "{app}"; Flags: ignoreversion

[Icons]
Name: "{userprograms}\DeyeMonitor"; Filename: "{app}\DeyeMonitor.exe"
Name: "{userdesktop}\DeyeMonitor"; Filename: "{app}\DeyeMonitor.exe"; Tasks: desktopicon

[Code]
const
  RunKey = 'Software\Microsoft\Windows\CurrentVersion\Run';

procedure CurUninstallStepChanged(CurUninstallStep: TUninstallStep);
var
  StartupCmd, AppPath: String;
begin
  if CurUninstallStep <> usUninstall then Exit;
  AppPath := ExpandConstant('{app}\DeyeMonitor.exe');
  if RegQueryStringValue(HKCU, RunKey, 'DeyeMonitor', StartupCmd) then
    if (CompareText(StartupCmd, AppPath) = 0) or
       (CompareText(StartupCmd, '"' + AppPath + '"') = 0) then
      RegDeleteValue(HKCU, RunKey, 'DeyeMonitor');
end;
