; Liora — Windows installer (Inno Setup 6).
;
; Compile:
;   "C:\Users\techn\AppData\Local\Programs\Inno Setup 6\ISCC.exe" liora-setup.iss
; Output:
;   ..\..\dist\Liora-Setup-0.1.0.exe
;
; Per-user install (no admin/UAC), 64-bit, bundles the native egui executable.
; The Rust binary embeds its fonts + window icon, so only the .exe is needed
; (Windows VC++ runtime is assumed present, as on any dev machine).

#define MyAppName "Liora"
#define MyAppVersion "0.1.0"
#define MyAppPublisher "Ayush Gupta"
#define MyAppExeName "liora-desktop.exe"
#define MyAppURL "https://github.com/learnerarchitecture-debug/Liora"

[Setup]
; Note: AppId uses the Inno `{{GUID}` convention (literal leading brace).
AppId={{B7E4E1E2-9C3A-4F5E-8A6D-2F1C0D3E4A5B}
AppName={#MyAppName}
AppVersion={#MyAppVersion}
AppPublisher={#MyAppPublisher}
AppPublisherURL={#MyAppURL}
AppSupportURL={#MyAppURL}
AppUpdatesURL={#MyAppURL}
DefaultDirName={localappdata}\Programs\{#MyAppName}
DefaultGroupName={#MyAppName}
DisableProgramGroupPage=yes
OutputDir=..\..\dist
OutputBaseFilename=Liora-Setup-{#MyAppVersion}
SetupIconFile=liora.ico
UninstallDisplayName={#MyAppName}
UninstallDisplayIcon={app}\{#MyAppExeName}
Compression=lzma2/max
SolidCompression=yes
WizardStyle=modern
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
PrivilegesRequired=lowest
PrivilegesRequiredOverridesAllowed=dialog
CloseApplications=yes
RestartApplications=no

[Languages]
Name: "english"; MessagesFile: "compiler:Default.isl"

[Tasks]
Name: "desktopicon"; Description: "{cm:CreateDesktopIcon}"; GroupDescription: "{cm:AdditionalIcons}"; Flags: unchecked

[Files]
; The native executable (built by `cargo build --release`).
Source: "..\target\release\{#MyAppExeName}"; DestDir: "{app}"; Flags: ignoreversion
; Optional brand artwork next to the install (skipped if absent).
Source: "..\..\brand\exports\png\liora-app-icon-512.png"; DestDir: "{app}"; DestName: "liora-app-icon.png"; Flags: ignoreversion skipifsourcedoesntexist

[Icons]
Name: "{group}\{#MyAppName}"; Filename: "{app}\{#MyAppExeName}"; IconFilename: "{app}\{#MyAppExeName}"
Name: "{group}\Uninstall {#MyAppName}"; Filename: "{uninstallexe}"
Name: "{autodesktop}\{#MyAppName}"; Filename: "{app}\{#MyAppExeName}"; IconFilename: "{app}\{#MyAppExeName}"; Tasks: desktopicon

[Run]
Filename: "{app}\{#MyAppExeName}"; Description: "{cm:LaunchProgram,{#MyAppName}}"; Flags: nowait postinstall skipifsilent