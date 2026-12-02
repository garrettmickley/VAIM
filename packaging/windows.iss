#define VaimVersion "1.0.0-beta.3"

[Setup]
AppName=VAIM
AppVersion={#VaimVersion}
VersionInfoVersion=1.0.0.3
VersionInfoTextVersion={#VaimVersion}
VersionInfoProductTextVersion={#VaimVersion}
DefaultDirName={localappdata}\Programs\VAIM
PrivilegesRequired=lowest
OutputDir=..\dist
OutputBaseFilename=VAIM-Windows-Setup
UninstallDisplayIcon={app}\vaim.exe
[Files]
Source: "..\target\release\vaim.exe"; DestDir: "{app}"
[Icons]
Name: "{userprograms}\VAIM"; Filename: "{app}\vaim.exe"
