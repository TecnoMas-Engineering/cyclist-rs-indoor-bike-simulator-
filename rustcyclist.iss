; Installer Windows di Cyclist-rs (Inno Setup 6): ISCC packaging\windows\rustcyclist.iss
; Prima di compilarlo prepara la cartella packaging\windows\deps\ (vedi LEGGIMI-pacchetti.md).

#define AppName "Cyclist-rs"
#define AppExe "rustcyclist.exe"
#define AppVersion "0.5.0"
#define Root "..\.."

[Setup]
AppId={{6B1D2E57-9C3A-4F7E-8B21-5A1C0157E500}
AppName={#AppName}
AppVersion={#AppVersion}
AppPublisher=TecnoMas Engineering
DefaultDirName={autopf}\{#AppName}
DefaultGroupName={#AppName}
OutputDir={#Root}\target\installer
OutputBaseFilename=Cyclist-rs-{#AppVersion}-setup
SetupIconFile={#Root}\assets\icon.ico
UninstallDisplayIcon={app}\{#AppExe}
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
; i video sono gia' compressi: lzma2/fast evita minuti di compressione inutile
Compression=lzma2/fast
SolidCompression=no
WizardStyle=modern
; licenza GPL mostrata (da accettare) durante l'installazione
LicenseFile={#Root}\LICENSE
PrivilegesRequired=admin

[Languages]
Name: "it"; MessagesFile: "compiler:Languages\Italian.isl"
Name: "en"; MessagesFile: "compiler:Default.isl"

[Tasks]
Name: "desktopicon"; Description: "{cm:CreateDesktopIcon}"; GroupDescription: "{cm:AdditionalIcons}"
Name: "antdriver"; Description: "Installa il driver WinUSB per la chiavetta ANT+ (collegala prima)"; Flags: unchecked

[Files]
Source: "{#Root}\target\x86_64-pc-windows-msvc\release\{#AppExe}"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#Root}\LICENSE"; DestDir: "{app}"; DestName: "LICENSE.txt"; Flags: ignoreversion
; ffmpeg / ffprobe accanto all'eseguibile
Source: "deps\ffmpeg.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "deps\ffprobe.exe"; DestDir: "{app}"; Flags: ignoreversion
; gpsbabel con le sue DLL Qt in una sottocartella: {app}\gpsbabel\gpsbabel.exe
Source: "deps\gpsbabel\*"; DestDir: "{app}\gpsbabel"; Flags: ignoreversion recursesubdirs createallsubdirs
; percorsi inclusi (sola lettura, letti dal programma in {app}\routes)
Source: "{#Root}\packaging\routes\*.rcx"; DestDir: "{app}\routes"; Flags: ignoreversion
; installatore driver WinUSB (libwdi)
Source: "deps\wdi-simple.exe"; DestDir: "{app}\tools"; Flags: ignoreversion

[Icons]
Name: "{group}\{#AppName}"; Filename: "{app}\{#AppExe}"
Name: "{group}\{cm:UninstallProgram,{#AppName}}"; Filename: "{uninstallexe}"
Name: "{autodesktop}\{#AppName}"; Filename: "{app}\{#AppExe}"; Tasks: desktopicon

[Run]
Filename: "{app}\tools\wdi-simple.exe"; Parameters: "--vid 0x0FCF --pid 0x1008 --type 0 --name ""ANT USB-m Stick"""; StatusMsg: "Driver ANT+ (USB-m)..."; Flags: runhidden waituntilterminated; Tasks: antdriver
Filename: "{app}\tools\wdi-simple.exe"; Parameters: "--vid 0x0FCF --pid 0x1009 --type 0 --name ""ANT USB-2 Stick"""; StatusMsg: "Driver ANT+ (USB2)..."; Flags: runhidden waituntilterminated; Tasks: antdriver
Filename: "{app}\{#AppExe}"; Description: "{cm:LaunchProgram,{#AppName}}"; Flags: nowait postinstall skipifsilent
