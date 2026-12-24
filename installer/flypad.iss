; FlyPad-Setup.exe: the app and, if the person wants it, the usbip-win2 driver that DualSense Mode needs.
; Built by .github/workflows/release.yml with Inno Setup 6, which passes these:
;   /DAppVersion=0.1.0  /DSource=<folder with flypad.exe and the licenses>  /DDriverSetup=<USBip-...-x64.exe>
;   /DDriverVersion=0.9.8.1  /O<output folder>

#if !Defined(AppVersion) || !Defined(Source) || !Defined(DriverSetup) || !Defined(DriverVersion)
  #error Missing /D option, see the top of this file
#endif

#define DriverFile ExtractFileName(DriverSetup)

[Setup]
; Identifies FlyPad for updates and removal. Never change it.
AppId={{596E39F2-44A2-47E4-A16A-644E64D74F6C}
AppName=FlyPad
AppVersion={#AppVersion}
AppVerName=FlyPad {#AppVersion}
VersionInfoVersion={#AppVersion}
DefaultDirName={autopf}\FlyPad
DisableProgramGroupPage=yes
; The driver is x64 only and asks for Windows 10 1903 or later.
ArchitecturesAllowed=x64os
ArchitecturesInstallIn64BitMode=x64os
MinVersion=10.0.18362
; Drivers can only be installed by an administrator.
PrivilegesRequired=admin
; The mutex of system/instance.rs: asks to quit FlyPad before updating or removing it.
AppMutex=FlyPad
OutputBaseFilename=FlyPad-Setup-v{#AppVersion}
SetupIconFile=..\fdspace\crates\fd-app\assets\flypad.ico
UninstallDisplayIcon={app}\flypad.exe
WizardStyle=modern
Compression=lzma2
SolidCompression=yes
ShowLanguageDialog=auto

[Languages]
Name: "en"; MessagesFile: "compiler:Default.isl"
Name: "pt"; MessagesFile: "compiler:Languages\BrazilianPortuguese.isl"

[CustomMessages]
en.DriverGroup=DualSense Mode:
pt.DriverGroup=Modo DualSense:
en.DriverTask=Install the usbip-win2 {#DriverVersion} driver. Only DualSense Mode needs it. Windows has to restart.
pt.DriverTask=Instalar o driver usbip-win2 {#DriverVersion}. Só o Modo DualSense precisa dele. É preciso reiniciar o Windows.
en.DriverInstalling=Installing the usbip-win2 driver...
pt.DriverInstalling=Instalando o driver usbip-win2...
en.DriverFailed=FlyPad was installed, but the usbip-win2 driver wasn't (code %1). Everything except DualSense Mode works. You can run this installer again to retry.
pt.DriverFailed=O FlyPad foi instalado, mas o driver usbip-win2 não (código %1). Tudo funciona, menos o Modo DualSense. Para tentar de novo, abra este instalador outra vez.

[Tasks]
; Not offered when any version is already installed: that one is left alone.
Name: "driver"; Description: "{cm:DriverTask}"; GroupDescription: "{cm:DriverGroup}"; Check: not DriverInstalled
Name: "desktopicon"; Description: "{cm:CreateDesktopIcon}"; GroupDescription: "{cm:AdditionalIcons}"; Flags: unchecked

[Files]
Source: "{#Source}\*"; DestDir: "{app}"; Flags: ignoreversion recursesubdirs
; The official installer, unmodified. It runs here, as the last file, because Setup calls NeedRestart right after the files:
; in [Run] or ssPostInstall it would be too late to ask for a restart.
Source: "{#DriverSetup}"; DestDir: "{tmp}"; Flags: deleteafterinstall nocompression; Tasks: driver; AfterInstall: InstallDriver

[Icons]
Name: "{autoprograms}\FlyPad"; Filename: "{app}\flypad.exe"
Name: "{autodesktop}\FlyPad"; Filename: "{app}\flypad.exe"; Tasks: desktopicon

[Run]
Filename: "{app}\flypad.exe"; Description: "{cm:LaunchProgram,FlyPad}"; Flags: postinstall nowait skipifsilent

[Code]
const
  DriverKey = 'Software\Microsoft\Windows\CurrentVersion\Uninstall\{199505b0-b93d-4521-a8c7-897818e0205a}_is1';
  DriverService = 'SYSTEM\CurrentControlSet\Services\usbip2_ude';
  RunKey = 'Software\Microsoft\Windows\CurrentVersion\Run';
  RestartCode = 3010;

var
  DriverNeedsRestart: Boolean;

{ Its uninstall entry is written before the driver itself, so look for both. }
function DriverInstalled: Boolean;
begin
  Result := RegKeyExists(HKLM64, DriverKey) and RegKeyExists(HKLM64, DriverService);
end;

procedure InstallDriver;
var
  Code: Integer;
begin
  WizardForm.StatusLabel.Caption := CustomMessage('DriverInstalling');
  { "compact" leaves out its own window, the SDK and the debug files. }
  if not Exec(ExpandConstant('{tmp}\{#DriverFile}'),
    '/VERYSILENT /SUPPRESSMSGBOXES /NORESTART /TYPE=compact /RESTARTEXITCODE=' + IntToStr(RestartCode),
    '', SW_HIDE, ewWaitUntilTerminated, Code) then
    Log('The driver installer did not start: ' + SysErrorMessage(Code))
  else
    Log('The driver installer returned ' + IntToStr(Code));
  { Not by the code: 0.9.8.1 sometimes crashes (0xC0000374) while closing, with everything already installed. }
  if DriverInstalled then
    DriverNeedsRestart := True
  else
    SuppressibleMsgBox(FmtMessage(CustomMessage('DriverFailed'), [IntToStr(Code)]), mbError, MB_OK, IDOK);
end;

function NeedRestart: Boolean;
begin
  Result := DriverNeedsRestart;
end;

{ "Start with Windows" is turned on inside the app, so Setup doesn't know about it. The driver stays:
  other programs may use it, and it has its own entry in Installed apps. }
procedure CurUninstallStepChanged(CurUninstallStep: TUninstallStep);
var
  Command: String;
begin
  if (CurUninstallStep = usPostUninstall) and RegQueryStringValue(HKCU, RunKey, 'FlyPad', Command) then
    if Pos(Lowercase(ExpandConstant('{app}\')), Lowercase(Command)) > 0 then
      RegDeleteValue(HKCU, RunKey, 'FlyPad');
end;
