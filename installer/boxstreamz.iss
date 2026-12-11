; Installateur Windows de BoxStreamz (Inno Setup 6).
; Construire : pwsh installer/build.ps1   (compile l'exe en release puis cet installateur)

#define AppName "BoxStreamz"
#ifndef AppVersion
  #define AppVersion "0.1.0"
#endif
#ifndef ExePath
  #define ExePath "..\dist\boxstreamz.exe"
#endif

[Setup]
AppId={{7C1B6F0E-3B5A-4C2E-9B7D-5E1A2F4C8D31}
AppName={#AppName}
AppVersion={#AppVersion}
AppPublisher=duckysface
AppPublisherURL=https://github.com/duckysface/boxstreamz
DefaultDirName={localappdata}\Programs\{#AppName}
DefaultGroupName={#AppName}
DisableProgramGroupPage=yes
; Installation pour l'utilisateur courant, sans droits administrateur.
PrivilegesRequired=lowest
OutputDir=..\dist
OutputBaseFilename=BoxStreamz-Setup-{#AppVersion}
SetupIconFile=..\dist\boxstreamz.ico
UninstallDisplayIcon={app}\boxstreamz.exe
UninstallDisplayName={#AppName}
Compression=lzma2/max
SolidCompression=yes
WizardStyle=modern
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
MinVersion=10.0.17763
CloseApplications=yes

[Languages]
Name: "fr"; MessagesFile: "compiler:Languages\French.isl"

[Tasks]
Name: "desktopicon"; Description: "Créer une icône sur le Bureau"; GroupDescription: "Raccourcis :"

[Files]
Source: "{#ExePath}"; DestDir: "{app}"; Flags: ignoreversion

[Icons]
Name: "{autoprograms}\{#AppName}\{#AppName}"; Filename: "{app}\boxstreamz.exe"
Name: "{autodesktop}\{#AppName}"; Filename: "{app}\boxstreamz.exe"; Tasks: desktopicon

[Run]
; Télécharge et compile toutes les listes de blocage (EasyList, uBlock, Brave, AdGuard, Liste FR, URLhaus…)
; dès l'installation, pour que la première app ouverte soit déjà protégée.
Filename: "{app}\boxstreamz.exe"; Parameters: "--update-filters"; StatusMsg: "Installation des listes de blocage des pubs et traqueurs (Brave, uBlock, AdGuard…)"; Flags: runhidden waituntilterminated
Filename: "{app}\boxstreamz.exe"; Description: "Lancer {#AppName}"; Flags: nowait postinstall skipifsilent
