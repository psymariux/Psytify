; Psytify: the Windows Setup installer (Inno Setup 6).
;
; Built by the release workflow (.github/workflows/release.yml, job `windows`) after `cargo build -p psytify --release`:
;   ISCC.exe /DAppTag=v1.2.3 /DAppVersion=1.2.3 /DAppNumericVersion=1.2.3 /Odist packaging\windows\psytify.iss
; gives dist\Psytify-Setup-v1.2.3-x64.exe. Without the /D values (a local try) it builds a 0.0.0-dev installer.
;
; - Per-user by default: no administrator rights, installed in %LOCALAPPDATA%\Programs\Psytify. The first page
;   offers "for all users" too (PrivilegesRequiredOverridesAllowed=dialog), which asks for elevation.
; - Start Menu entry; Desktop shortcut as an option (unchecked).
; - Uninstaller registered in Settings > Apps (and in Control Panel). It removes the program files and the
;   shortcuts; the user's data (%APPDATA%\psytify: settings, session) and the downloaded songs are kept.
; - Upgrades: running a newer Setup installs over the old one (same AppId), closing Psytify first if it is open.

#ifndef AppVersion
  #define AppVersion "0.0.0-dev"
#endif
#ifndef AppNumericVersion
  #define AppNumericVersion "0.0.0"
#endif
#ifndef AppTag
  #define AppTag "v" + AppVersion
#endif

#define AppName "Psytify"
#define AppExe "psytify.exe"
#define AppUrl "https://github.com/psymariux/Psytify"
; The repository root, relative to this file.
#define Root "..\.."

[Setup]
; The AppId identifies the installation for upgrades and for the uninstaller: never change it.
AppId={{D8E624BB-2C86-4981-B162-7BA229BB4465}
AppName={#AppName}
AppVersion={#AppVersion}
AppVerName={#AppName} {#AppVersion}
AppPublisher={#AppName}
AppPublisherURL={#AppUrl}
AppSupportURL={#AppUrl}/issues
AppUpdatesURL={#AppUrl}/releases
AppCopyright=Psytify contributors, AGPL-3.0-only
VersionInfoVersion={#AppNumericVersion}
VersionInfoProductName={#AppName}
VersionInfoDescription={#AppName} Setup
; Per-user unless the user picks "all users": {autopf} is then %LOCALAPPDATA%\Programs.
PrivilegesRequired=lowest
PrivilegesRequiredOverridesAllowed=dialog
DefaultDirName={autopf}\{#AppName}
DefaultGroupName={#AppName}
DisableProgramGroupPage=yes
; The app is a 64-bit build, Windows 10 or later.
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
MinVersion=10.0
SetupIconFile={#Root}\design\assets\icons\psytify.ico
UninstallDisplayIcon={app}\{#AppExe}
UninstallDisplayName={#AppName}
WizardStyle=modern
OutputBaseFilename=Psytify-Setup-{#AppTag}-x64
Compression=lzma2/max
SolidCompression=yes
; An open Psytify is closed (Restart Manager) before its files are replaced. Psytify does not register for a
; Restart Manager restart, so Setup does not restart it that way: the [Run] entry below starts it again (also in
; a silent run, which is how the in-app updater installs).
CloseApplications=force
RestartApplications=no

[Languages]
Name: "english"; MessagesFile: "compiler:Default.isl"
Name: "italian"; MessagesFile: "compiler:Languages\Italian.isl"

[Tasks]
Name: "desktopicon"; Description: "{cm:CreateDesktopIcon}"; GroupDescription: "{cm:AdditionalIcons}"; Flags: unchecked

[Files]
Source: "{#Root}\target\release\{#AppExe}"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#Root}\LICENSE"; DestDir: "{app}"; DestName: "LICENSE.txt"
Source: "{#Root}\THIRD_PARTY_NOTICES.md"; DestDir: "{app}"
Source: "{#Root}\design\assets\fonts\*-OFL.txt"; DestDir: "{app}\licenses"

[Icons]
Name: "{autoprograms}\{#AppName}"; Filename: "{app}\{#AppExe}"; WorkingDir: "{app}"
Name: "{autodesktop}\{#AppName}"; Filename: "{app}\{#AppExe}"; WorkingDir: "{app}"; Tasks: desktopicon

[Run]
Filename: "{app}\{#AppExe}"; Description: "{cm:LaunchProgram,{#StringChange(AppName, '&', '&&')}}"; Flags: nowait postinstall runasoriginaluser

[UninstallDelete]
; Only the install folder itself, once the uninstaller has emptied it: the user's data lives elsewhere.
Type: dirifempty; Name: "{app}"
