; What Tiro's Windows installer does (Inno Setup 6). Built by tools\package.ps1 from target\package\Tiro.
; Per user, no administrator rights; based on the script `nsh package` writes. Nobody sees its
; pages: Tiro's own installer (crates\tiro\src\installer.rs) carries it and runs it out of sight
; with what the owner chose, and so does an update (/UPDATE).
#define AppVersion GetEnv("TIRO_VERSION")

[Setup]
AppId=dev.tiro.app
AppName=Tiro
AppVersion={#AppVersion}
AppVerName=Tiro {#AppVersion}
AppPublisher=Tiro
DefaultDirName={autopf}\Tiro
DefaultGroupName=Tiro
DisableProgramGroupPage=yes
DisableDirPage=auto
PrivilegesRequired=lowest
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
MinVersion=10.0.17763
OutputDir=..\target\package
OutputBaseFilename=Tiro-{#AppVersion}-inno
SetupIconFile=..\crates\tiro\assets\tiro.ico
LicenseFile=..\LICENSE
Compression=lzma2/ultra64
SolidCompression=yes
WizardStyle=modern
CloseApplications=force
UninstallDisplayIcon={app}\tiro.ico
UninstallDisplayName=Tiro
#ifdef Sign
; The "tiro" sign tool is defined by tools\package.ps1 (ISCC /S) and runs tools\sign.ps1.
SignTool=tiro
SignedUninstaller=yes
#endif

[Languages]
Name: "es"; MessagesFile: "compiler:Languages\Spanish.isl"
Name: "en"; MessagesFile: "compiler:Default.isl"

[CustomMessages]
es.StartupGroup=Inicio
es.Startup=Iniciar Tiro con el sistema (recomendado). Si no lo activas, tendrás que abrir Tiro cada vez que quieras dictar.
en.StartupGroup=Startup
en.Startup=Start Tiro when I sign in (recommended). Otherwise you will have to open Tiro each time you want to dictate.

[Tasks]
Name: "startup"; Description: "{cm:Startup}"; GroupDescription: "{cm:StartupGroup}"
Name: "desktopicon"; Description: "{cm:CreateDesktopIcon}"; GroupDescription: "{cm:AdditionalIcons}"; Flags: unchecked

[InstallDelete]
Type: filesandordirs; Name: "{app}\runtime"

[Files]
; The two Vulkan libraries first, one after the other: they are much alike, and the second
; packs into little while the first is within the compressor's reach (64 MB).
Source: "..\target\package\Tiro\runtime\llama\ggml-vulkan.dll"; DestDir: "{app}\runtime\llama"; Flags: ignoreversion
Source: "..\target\package\Tiro\runtime\transcribe\ggml-vulkan.dll"; DestDir: "{app}\runtime\transcribe"; Flags: ignoreversion
Source: "..\target\package\Tiro\*"; Excludes: "ggml-vulkan.dll"; DestDir: "{app}"; Flags: ignoreversion recursesubdirs createallsubdirs

[Registry]
; NSH's launch-at-login value, so the app's own switch shows it on, with --login: that start
; alone stays in the tray (crates/tiro/src/login.rs). An update leaves it as the owner has it:
; they may have turned it off in the app since.
Root: HKCU; Subkey: "Software\Microsoft\Windows\CurrentVersion\Run"; ValueType: string; ValueName: "dev.tiro.app"; ValueData: """{app}\Tiro.exe"" --login"; Tasks: startup; Check: not Updating; Flags: uninsdeletevalue

[Icons]
Name: "{autoprograms}\Tiro"; Filename: "{app}\Tiro.exe"; IconFilename: "{app}\tiro.ico"; AppUserModelID: "dev.tiro.app"
Name: "{autodesktop}\Tiro"; Filename: "{app}\Tiro.exe"; IconFilename: "{app}\tiro.ico"; AppUserModelID: "dev.tiro.app"; Tasks: desktopicon; Check: not Updating

[Run]
; The libraries of the runtimes and the two programs are stored compressed by the file system
; (LZX, as Windows keeps its own): a third of the disk, the same bytes when read. Where the
; disk cannot (not NTFS), they stay as they are.
Filename: "{sys}\compact.exe"; Parameters: "/c /a /i /q /exe:lzx /s:""{app}\runtime"""; Flags: runhidden
Filename: "{sys}\compact.exe"; Parameters: "/c /a /i /q /exe:lzx ""{app}\Tiro.exe"" ""{app}\tiro-engine.exe"""; Flags: runhidden
Filename: "{app}\Tiro.exe"; Description: "{cm:LaunchProgram,Tiro}"; Flags: nowait postinstall skipifsilent
; An update is silent, so the entry above is skipped: this one opens Tiro again, in the tray.
Filename: "{app}\Tiro.exe"; Parameters: "--login"; Flags: nowait; Check: Updating

[UninstallRun]
Filename: "{cmd}"; Parameters: "/C taskkill /IM tiro-engine.exe /F & taskkill /IM llama-server.exe /F"; Flags: runhidden; RunOnceId: "StopEngine"

[Code]
{ Tiro runs its own installer with /UPDATE to update itself (crates/tiro/src/update.rs):
  silent, Tiro opened again at the end, and nothing the owner chose since the first install
  written over. }
function Updating: Boolean;
var
  I: Integer;
begin
  Result := False;
  for I := 1 to ParamCount do
    if CompareText(ParamStr(I), '/UPDATE') = 0 then
      Result := True;
end;
