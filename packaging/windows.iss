[Setup]
AppName=VAIM
AppVersion=0.1.0
DefaultDirName={localappdata}\Programs\VAIM
PrivilegesRequired=lowest
OutputDir=..\dist
OutputBaseFilename=VAIM-Windows-Setup
UninstallDisplayIcon={app}\vaim.exe
[Files]
Source: "..\target\release\vaim.exe"; DestDir: "{app}"
[Icons]
Name: "{userprograms}\VAIM"; Filename: "{app}\vaim.exe"
