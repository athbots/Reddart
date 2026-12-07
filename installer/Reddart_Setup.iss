; Reddart Video Studio ÃƒÂ¢Ã¢â€šÂ¬Ã¢â‚¬Â Commercial Windows Installer Script (Inno Setup 6)
; Compiles cleanly via: iscc installer\Reddart_Setup.iss

#define MyAppName "Reddart Studio"
#define MyAppVersion "2.0.0"
#define MyAppPublisher "Reddart Team"
#define MyAppURL "https://athbots.github.io/Reddart/"
#define MyAppExeName "Reddart.exe"
#define MyAppAssocName "Reddart Video Project"
#define MyAppAssocExt ".reddart"
#define MyAppAssocKey StringChange(MyAppAssocName, " ", "") + MyAppAssocExt

[Setup]
AppId={{8F64D43B-9C51-4A1E-A287-33A0D7E20B11}
AppName={#MyAppName}
AppVersion={#MyAppVersion}
AppVerName={#MyAppName} {#MyAppVersion}
AppPublisher={#MyAppPublisher}
AppPublisherURL={#MyAppURL}
AppSupportURL=https://github.com/athbots/Reddart/issues
AppUpdatesURL=https://github.com/athbots/Reddart/releases
DefaultDirName={autopf}\{#MyAppName}
DisableProgramGroupPage=yes
LicenseFile=..\EULA.txt
OutputDir=..\ready_to_use\windows
OutputBaseFilename=Reddart-v{#MyAppVersion}-Windows-x86_64-Setup
Compression=lzma2/ultra64
SolidCompression=yes
WizardStyle=modern
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
ChangesAssociations=yes
PrivilegesRequiredOverridesAllowed=dialog

[Languages]
Name: "english"; MessagesFile: "compiler:Default.isl"

[Tasks]
Name: "desktopicon"; Description: "{cm:CreateDesktopIcon}"; GroupDescription: "{cm:AdditionalIcons}"
Name: "associateproject"; Description: "Associate .reddart timeline project files with Reddart Studio"; GroupDescription: "File Associations"

[Files]
Source: "..\ready_to_use\windows\Reddart.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\ready_to_use\windows\README_WINDOWS.txt"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\ready_to_use\windows\README_QUICKSTART.txt"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\ready_to_use\windows\VERSION.txt"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\ready_to_use\windows\Reddart_Master_Demo.mp4"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\ready_to_use\windows\samples\*"; DestDir: "{app}\samples"; Flags: ignoreversion recursesubdirs createallsubdirs
Source: "..\LICENSE"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\EULA.txt"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\scripts\setup_ffmpeg.ps1"; DestDir: "{app}"; Flags: ignoreversion

[Icons]
Name: "{autoprograms}\{#MyAppName}"; Filename: "{app}\{#MyAppExeName}"
Name: "{autodesktop}\{#MyAppName}"; Filename: "{app}\{#MyAppExeName}"; Tasks: desktopicon

[Registry]
Root: HKA; Subkey: "Software\Classes\{#MyAppAssocExt}\OpenWithProgids"; ValueType: string; ValueName: "{#MyAppAssocKey}"; ValueData: ""; Flags: uninsdeletevalue; Tasks: associateproject
Root: HKA; Subkey: "Software\Classes\{#MyAppAssocKey}"; ValueType: string; ValueName: ""; ValueData: "{#MyAppAssocName}"; Flags: uninsdeletekey; Tasks: associateproject
Root: HKA; Subkey: "Software\Classes\{#MyAppAssocKey}\DefaultIcon"; ValueType: string; ValueName: ""; ValueData: "{app}\{#MyAppExeName},0"; Tasks: associateproject
Root: HKA; Subkey: "Software\Classes\{#MyAppAssocKey}\shell\open\command"; ValueType: string; ValueName: ""; ValueData: """{app}\{#MyAppExeName}"" ""%1"""; Tasks: associateproject

[Run]
Filename: "{app}\{#MyAppExeName}"; Description: "{cm:LaunchProgram,{#StringChange(MyAppName, '&', '&&')}}"; Flags: nowait postinstall skipifsilent

