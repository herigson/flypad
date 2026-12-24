; FlyPad-Setup.exe: installs FlyPad for the person who runs it, without asking for an administrator.
; The driver of DualSense Mode isn't handled here: it is inside flypad.exe, which installs it from a button.
; Built by .github/workflows/release.yml with Inno Setup 6, which passes these:
;   /DAppVersion=0.1.0  /DProgram=<path of flypad.exe>  /O<output folder>

#if !Defined(AppVersion) || !Defined(Program)
  #error Missing /D option, see the top of this file
#endif

[Setup]
; Identifies FlyPad for updates and removal. Never change it.
AppId={{596E39F2-44A2-47E4-A16A-644E64D74F6C}
AppName=FlyPad
AppVersion={#AppVersion}
AppVerName=FlyPad {#AppVersion}
AppPublisherURL=https://github.com/herigson/flypad
VersionInfoVersion={#AppVersion}
; For one person: %LOCALAPPDATA%\Programs\FlyPad.
PrivilegesRequired=lowest
DefaultDirName={autopf}\FlyPad
; A single page, with the Install button. /DIR= still chooses another folder.
DisableDirPage=yes
DisableProgramGroupPage=yes
; What the driver asks for.
ArchitecturesAllowed=x64os
ArchitecturesInstallIn64BitMode=x64os
MinVersion=10.0.18362
; The mutex of system/instance.rs: asks to quit FlyPad before updating or removing it.
AppMutex=FlyPad
OutputBaseFilename=FlyPad-Setup
SetupIconFile=..\fdspace\crates\fd-app\assets\flypad.ico
UninstallDisplayIcon={app}\flypad.exe
WizardStyle=modern
Compression=lzma2
ShowLanguageDialog=auto

[Languages]
Name: "en"; MessagesFile: "compiler:Default.isl"
Name: "pt"; MessagesFile: "compiler:Languages\BrazilianPortuguese.isl"

[Files]
Source: "{#Program}"; DestDir: "{app}"; Flags: ignoreversion

[Icons]
Name: "{autoprograms}\FlyPad"; Filename: "{app}\flypad.exe"

[Run]
Filename: "{app}\flypad.exe"; Description: "{cm:LaunchProgram,FlyPad}"; Flags: postinstall nowait skipifsilent

[Code]
const
  RunKey = 'Software\Microsoft\Windows\CurrentVersion\Run';

{ "Start with Windows" is turned on inside the app, so Setup doesn't know about it. The driver stays: other programs may
  use it, and it has its own entry in Installed apps. }
procedure CurUninstallStepChanged(CurUninstallStep: TUninstallStep);
var
  Command: String;
begin
  if (CurUninstallStep = usPostUninstall) and RegQueryStringValue(HKCU, RunKey, 'FlyPad', Command) then
    if Pos(Lowercase(ExpandConstant('{app}\')), Lowercase(Command)) > 0 then
      RegDeleteValue(HKCU, RunKey, 'FlyPad');
end;
