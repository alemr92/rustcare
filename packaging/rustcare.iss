[Setup]
AppName=RustCare Pro
AppVersion=0.1.0
AppPublisher=RustCare
DefaultDirName={autopf}\RustCarePro
DefaultGroupName=RustCare Pro
OutputDir=..\dist
OutputBaseFilename=RustCarePro-Setup-x64
Compression=lzma2
SolidCompression=yes
PrivilegesRequired=lowest

[Files]
Source: "..\dist\RustCarePro\RustCarePro.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\dist\RustCarePro\rules\*"; DestDir: "{app}\rules"; Flags: ignoreversion recursesubdirs createallsubdirs

[Icons]
Name: "{group}\RustCare Pro"; Filename: "{app}\RustCarePro.exe"; Parameters: "--live"
Name: "{autodesktop}\RustCare Pro"; Filename: "{app}\RustCarePro.exe"; Parameters: "--live"
