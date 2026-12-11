#define VaimVersion "1.0.0-beta.5"

[Setup]
AppName=VAIM
AppVersion={#VaimVersion}
VersionInfoVersion=1.0.0.5
VersionInfoTextVersion={#VaimVersion}
VersionInfoProductTextVersion={#VaimVersion}
DefaultDirName={localappdata}\Programs\VAIM
PrivilegesRequired=lowest
OutputDir=..\dist
OutputBaseFilename=VAIM-Windows-Setup
SetupIconFile=..\src\assets\app-icon\vaim.ico
UninstallDisplayIcon={app}\vaim.exe
[Files]
Source: "..\target\release\vaim.exe"; DestDir: "{app}"
[Icons]
Name: "{userprograms}\VAIM"; Filename: "{app}\vaim.exe"

[Run]
Filename: "{app}\vaim.exe"; Flags: nowait; Check: IsInAppUpdate

[Code]
function IsInAppUpdate: Boolean;
begin
  Result := ExpandConstant('{param:VAIMUPDATE|0}') = '1';
end;
