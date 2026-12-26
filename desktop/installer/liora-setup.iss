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
; Release builds may override with ISCC /DMyAppVersion=0.2.0.
#ifndef MyAppVersion
  #define MyAppVersion "0.1.5"
#endif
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
UninstallDisplayIcon={app}\liora.ico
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
Name: "firewall"; Description: "Allow Liora through Windows Firewall so nearby devices can connect (recommended)"

[Files]
; The native executable (built by `cargo build --release`).
Source: "..\target\release\{#MyAppExeName}"; DestDir: "{app}"; Flags: ignoreversion
; Multi-size app icon: shortcuts point at this file so the mark is always
; shown even if the shell hasn't refreshed the exe's embedded icon cache.
Source: "liora.ico"; DestDir: "{app}"; Flags: ignoreversion
; Optional brand artwork next to the install (skipped if absent).
Source: "..\..\brand\exports\png\liora-app-icon-512.png"; DestDir: "{app}"; DestName: "liora-app-icon.png"; Flags: ignoreversion skipifsourcedoesntexist

[Icons]
Name: "{group}\{#MyAppName}"; Filename: "{app}\{#MyAppExeName}"; IconFilename: "{app}\liora.ico"
Name: "{group}\Uninstall {#MyAppName}"; Filename: "{uninstallexe}"; IconFilename: "{app}\liora.ico"
Name: "{autodesktop}\{#MyAppName}"; Filename: "{app}\{#MyAppExeName}"; IconFilename: "{app}\liora.ico"; Tasks: desktopicon

[Run]
Filename: "{app}\{#MyAppExeName}"; Description: "{cm:LaunchProgram,{#MyAppName}}"; Flags: nowait postinstall skipifsilent

[Code]
function ConfigureFirewall(): Boolean;
var
  ExePath, AddParams, Combined: String;
  ResultCode: Integer;
begin
  ExePath := ExpandConstant('{app}\{#MyAppExeName}');
  AddParams := 'advfirewall firewall add rule name="Liora" dir=in action=allow program="' + ExePath + '" enable=yes profile=any';
  // If Setup is already elevated, configure the rule directly.
  Exec(ExpandConstant('{sys}\netsh.exe'), 'advfirewall firewall delete rule name="Liora"', '', SW_HIDE, ewWaitUntilTerminated, ResultCode);
  if Exec(ExpandConstant('{sys}\netsh.exe'), AddParams, '', SW_HIDE, ewWaitUntilTerminated, ResultCode) and (ResultCode = 0) then
  begin
    Result := True;
    exit;
  end;
  // Otherwise ask for elevation once for both operations. Cancelling UAC is
  // harmless: Windows will still prompt the first time Liora listens.
  Combined := '/c netsh advfirewall firewall delete rule name="Liora" >nul 2>&1 & netsh ' + AddParams;
  try
    Result := ShellExec('runas', ExpandConstant('{sys}\cmd.exe'), Combined, '', SW_HIDE, ewWaitUntilTerminated, ResultCode) and (ResultCode = 0);
  except
    Result := False;
  end;
end;

procedure CurStepChanged(CurStep: TSetupStep);
begin
  if (CurStep = ssPostInstall) and (not WizardSilent) and WizardIsTaskSelected('firewall') then
    ConfigureFirewall();
end;