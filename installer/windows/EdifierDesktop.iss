#ifndef MyAppVersion
  #define MyAppVersion "1.3.2"
#endif

[Setup]
AppId={{8D6D7A38-6A2F-4E9C-A7F1-5B90A7D30600}
AppName=Edifier Desktop
AppVersion={#MyAppVersion}
AppPublisher=Droid567492 (Community / AI-Assisted)
AppPublisherURL=https://github.com/Droid567492/EdifierDesktop
AppSupportURL=https://github.com/Droid567492/EdifierDesktop/issues
AppUpdatesURL=https://github.com/Droid567492/EdifierDesktop/releases
DefaultDirName={autopf}\EdifierDesktop
UsePreviousAppDir=no
DefaultGroupName=Edifier Desktop
UsePreviousGroup=no
DisableProgramGroupPage=yes
LicenseFile=..\..\LICENSE
OutputDir=..\..\dist
OutputBaseFilename=EdifierDesktop-v{#MyAppVersion}-win64-setup
SetupIconFile=..\..\build\app.ico
UninstallDisplayIcon={app}\EdifierDesktop.exe
Compression=lzma2/max
SolidCompression=yes
WizardStyle=modern
PrivilegesRequired=lowest
PrivilegesRequiredOverridesAllowed=dialog
CloseApplications=force
RestartApplications=yes

[Languages]
Name: "english"; MessagesFile: "compiler:Default.isl"

[Tasks]
Name: "desktopicon"; Description: "{cm:CreateDesktopIcon}"; GroupDescription: "{cm:AdditionalIcons}"; Flags: unchecked
Name: "autostart"; Description: "Start with Windows (quietly in the system tray)"; GroupDescription: "Startup:"

[Files]
Source: "..\..\dist\EdifierDesktop.exe"; DestDir: "{app}"; Flags: ignoreversion

[InstallDelete]
Type: filesandordirs; Name: "{autoprograms}\Edifier M60 Studio Control"
Type: filesandordirs; Name: "{autoprograms}\Edifier Desktop Control"

[Icons]
Name: "{group}\Edifier Desktop"; Filename: "{app}\EdifierDesktop.exe"
Name: "{group}\Uninstall Edifier Desktop"; Filename: "{uninstallexe}"
Name: "{autodesktop}\Edifier Desktop"; Filename: "{app}\EdifierDesktop.exe"; Tasks: desktopicon

[Registry]
Root: HKCU; Subkey: "Software\Microsoft\Windows\CurrentVersion\Run"; ValueName: "EdifierM60Control"; Flags: deletevalue
Root: HKCU; Subkey: "Software\Microsoft\Windows\CurrentVersion\Run"; ValueType: string; ValueName: "EdifierDesktop"; ValueData: """{app}\EdifierDesktop.exe"" --background"; Flags: uninsdeletevalue; Tasks: autostart

[Run]
Filename: "{app}\EdifierDesktop.exe"; Description: "{cm:LaunchProgram,Edifier Desktop}"; Flags: nowait postinstall skipifsilent
