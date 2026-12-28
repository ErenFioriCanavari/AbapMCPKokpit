; SAP Kokpit kurulum sihirbazı. Derleyen: betikler\derle.ps1 (Inno Setup 6).
; Program herkes için aynıdır ve Program Files'a gider. Kullanıcıya ve müşterilere özel her şey sihirbazda
; seçilen proje klasöründedir; onu Kokpit.exe --kur hazırlar. Kaldırma o klasöre ve kasadaki şifrelere dokunmaz.
;
; Sessiz güncelleme (Kokpit başlatır): /SILENT /SUPPRESSMSGBOXES /NORESTART /PROJE="<klasör>"

#ifndef Surum
  #error Surum verilmedi; betikler\derle.ps1 kullanin.
#endif

[Setup]
AppId={{B6E0B2C5-2F0B-4B53-9E0D-6A3C1F7D5E18}
AppName=SAP Kokpit
AppVersion={#Surum}
AppVerName=SAP Kokpit {#Surum}
AppPublisher=SAP Kokpit
AppPublisherURL=https://github.com/ErenFioriCanavari/AbapMCPKokpit
VersionInfoVersion={#Surum}
DefaultDirName={autopf}\SAP Kokpit
DisableDirPage=yes
DisableProgramGroupPage=yes
DisableReadyPage=no
PrivilegesRequired=admin
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
MinVersion=10.0
WizardStyle=modern dynamic
SetupIconFile={#Kok}\crates\kokpit\icons\icon.ico
UninstallDisplayIcon={app}\Kokpit.exe
UninstallDisplayName=SAP Kokpit
Compression=lzma2/max
SolidCompression=yes
OutputDir={#Cikti}
OutputBaseFilename=SAP-Kokpit-Setup
CloseApplications=no
ShowLanguageDialog=auto

[Languages]
Name: "tr"; MessagesFile: "compiler:Languages\Turkish.isl"
Name: "en"; MessagesFile: "compiler:Default.isl"

[Messages]
tr.ReadyLabel2a=Kurmak için Kur'a, bir şeyi değiştirmek için Önceki'ye basın.
tr.FinishedLabel=[name] kuruldu. Başlat menüsünden veya masaüstündeki kısayoldan açabilirsiniz.
en.FinishedLabel=[name] is installed. Open it from the Start menu or the desktop shortcut.

[CustomMessages]
tr.FolderTitle=Proje klasörü
en.FolderTitle=Project folder
tr.FolderSub=Müşterileriniz nerede dursun?
en.FolderSub=Where should your customers be kept?
tr.FolderText=Size, müşterilerinize ve bu bilgisayara özel her şey bu klasörde durur: müşteri klasörleri, kurallar, ayarlar ve yedekler. Program buraya kurulmaz.%n%nKokpit'i daha önce kullandıysanız aynı klasörü seçin; içindekiler olduğu gibi kalır.
en.FolderText=Everything specific to you, your customers and this computer is kept in this folder: customer folders, rules, settings and backups. The program itself is not installed here.%n%nIf you have used Kokpit before, choose the same folder; its contents stay as they are.
tr.FolderLabel=Klasör:
en.FolderLabel=Folder:
tr.DevTitle=Geliştirici adı
en.DevTitle=Developer name
tr.DevSub=SAP'deki kullanıcı adınız nedir?
en.DevSub=What is your SAP user name?
tr.DevText=Request açıklamalarına ve revizyon notlarına bu ad yazılır. Sonradan Ayarlar'dan değiştirebilirsiniz.
en.DevText=This name is written in transport request descriptions and revision notes. You can change it later in Settings.
tr.DevLabel=Ad (ör. AYILMAZ):
en.DevLabel=Name (e.g. AYILMAZ):
tr.DevBad=Ad 1-12 karakter olmalı; yalnızca İngilizce harf, rakam, nokta, tire ve alt çizgi içerebilir.
en.DevBad=The name must be 1-12 characters long and contain only English letters, digits, dots, hyphens and underscores.
tr.FolderBad=Klasörün tam yolunu seçin (ör. C:\MCP). Sürücünün kendisi seçilemez.
en.FolderBad=Choose a full folder path (e.g. C:\MCP). A drive itself cannot be used.
tr.FolderSystem=Proje klasörü Windows veya Program Files içinde olamaz; Kokpit oraya yazamaz.
en.FolderSystem=The project folder cannot be inside Windows or Program Files; Kokpit cannot write there.
tr.FolderCloud=Bu klasör bulutla eşitleniyor gibi görünüyor. Müşteri dosyaları buluta gider ve eşitleme açık dosyaları kilitleyebilir.%n%nYine de kullanılsın mı?
en.FolderCloud=This folder seems to be synced to the cloud. Customer files would be uploaded and syncing can lock open files.%n%nUse it anyway?
tr.Running=SAP Kokpit açık. Pencereyi kapatın; saatin yanında simgesi duruyorsa sağ tıklayıp Çıkış'ı seçin. Sonra Yeniden Dene'ye basın.
en.Running=SAP Kokpit is open. Close its window; if its icon stays next to the clock, right-click it and choose Quit. Then choose Retry.
tr.PrepareFailed=Program kuruldu ama proje klasörü hazırlanamadı. Kokpit açılınca klasörü yeniden soracak.
en.PrepareFailed=The program is installed but the project folder could not be prepared. Kokpit will ask for it again when it opens.
tr.MemoFolder=Proje klasörü:
en.MemoFolder=Project folder:
tr.MemoDev=Geliştirici adı:
en.MemoDev=Developer name:
tr.MemoProgram=Program:
en.MemoProgram=Program:
tr.ToolsGroup=Gerekli programlar:
en.ToolsGroup=Required programs:
tr.ToolsTask=Eksik olanları da kur (VS Code, Node.js, Claude Code)
en.ToolsTask=Also install the missing ones (VS Code, Node.js, Claude Code)
tr.WebViewStep=Microsoft WebView2 kuruluyor…
en.WebViewStep=Installing Microsoft WebView2…
tr.WebViewFailed=Microsoft WebView2 kurulamadı. Kokpit'in penceresi onsuz açılmaz; şu adresten kurun:%n%nhttps://developer.microsoft.com/microsoft-edge/webview2/
en.WebViewFailed=Microsoft WebView2 could not be installed. The Kokpit window does not open without it; install it from:%n%nhttps://developer.microsoft.com/microsoft-edge/webview2/

[Tasks]
; Sessiz güncelleme program kurmaz. Programları Kokpit ilk açılışta kurar, WebView2'yi sihirbaz.
Name: "gerekenler"; Description: "{cm:ToolsTask}"; GroupDescription: "{cm:ToolsGroup}"; Check: not WizardSilent

[InstallDelete]
Type: files; Name: "{app}\*.eski"

[Files]
Source: "{#Derleme}\Kokpit.exe"; DestDir: "{app}"; Flags: ignoreversion; BeforeInstall: MoveAside
Source: "{#Derleme}\vsp-baslat.exe"; DestDir: "{app}"; Flags: ignoreversion; BeforeInstall: MoveAside
Source: "{#Sunucu}\sap-adt-mcp.mjs"; DestDir: "{app}"; Flags: ignoreversion; BeforeInstall: MoveAside
Source: "{#Vsp}\vsp.exe"; DestDir: "{app}\tools\vsp"; Flags: ignoreversion; BeforeInstall: MoveAside
Source: "{#Vsp}\LICENSE"; DestDir: "{app}\lisanslar"; DestName: "vsp-LICENSE.txt"; Flags: ignoreversion
Source: "{#Kok}\ui\yazi\*.txt"; DestDir: "{app}\lisanslar"; Flags: ignoreversion

[Icons]
Name: "{autoprograms}\SAP Kokpit"; Filename: "{app}\Kokpit.exe"

[Run]
Filename: "{app}\Kokpit.exe"; Description: "{cm:LaunchProgram,SAP Kokpit}"; Flags: nowait postinstall skipifsilent runasoriginaluser
Filename: "{app}\Kokpit.exe"; Flags: nowait runasoriginaluser; Check: WizardSilent

[UninstallDelete]
Type: files; Name: "{app}\*.eski"
Type: files; Name: "{app}\tools\vsp\*.eski"
Type: files; Name: "{userdesktop}\SAP Kokpit.lnk"

[Code]
const
  AppRunning = 'com.teampro.sapkokpit-sim';
  SetupStarted = 'SAP-Kokpit-Kurulum';

var
  FolderPage: TInputDirWizardPage;
  DevPage: TInputQueryWizardPage;
  DevFor: String;

{ Kokpit.exe bu adı bekler: izin sorusuna Evet denmeden kendini kapatmaz. }
function InitializeSetup(): Boolean;
var
  I: Integer;
begin
  Result := True;
  CreateMutex(SetupStarted);
  for I := 1 to 75 do
  begin
    if not CheckForMutexes(AppRunning) then Exit;
    if not WizardSilent then Break;
    Sleep(200);
  end;
  while CheckForMutexes(AppRunning) and not WizardSilent do
    if MsgBox(CustomMessage('Running'), mbInformation, MB_RETRYCANCEL) <> IDRETRY then
    begin
      Result := False;
      Exit;
    end;
end;

{ Açık Claude oturumlarının kullandığı dosyanın üzerine yazılamaz ama adı değiştirilebilir. }
procedure MoveAside();
var
  F: String;
begin
  F := ExpandConstant(CurrentFileName);
  if FileExists(F) and not DeleteFile(F) then
    RenameFile(F, F + '.' + GetDateTimeString('yyyymmdd-hhnnss', #0, #0) + '.eski');
end;

function Tidy(S: String): String;
begin
  Result := RemoveBackslashUnlessRoot(Trim(S));
end;

{ 1.7 ve öncesinde program proje klasörünün içindeydi; masaüstü kısayolu orayı gösterir. }
function OldProject(): String;
var
  Shell, Link: Variant;
  F, T: String;
  I: Integer;
begin
  Result := '';
  F := ExpandConstant('{userdesktop}\SAP Kokpit.lnk');
  if not FileExists(F) then Exit;
  try
    Shell := CreateOleObject('WScript.Shell');
    Link := Shell.CreateShortcut(F);
    T := Link.TargetPath;
    I := Pos('\_kokpit\bin\kokpit.exe', Lowercase(T));
    if I > 0 then Result := Copy(T, 1, I - 1);
  except
  end;
end;

function KnownProject(): String;
begin
  Result := Tidy(ExpandConstant('{param:PROJE|}'));
  if Result = '' then RegQueryStringValue(HKCU, 'Software\SAP Kokpit', 'ProjeKlasoru', Result);
  if Result = '' then Result := OldProject();
end;

{ ayarlar.json içindeki "developer" değeri. }
function KnownDeveloper(Folder: String): String;
var
  A: AnsiString;
  S: String;
  I: Integer;
begin
  Result := '';
  if not LoadStringFromFile(Folder + '\_kokpit\ayarlar.json', A) then Exit;
  S := String(A);
  I := Pos('"developer"', S);
  if I = 0 then Exit;
  S := Copy(S, I + 11, Length(S));
  I := Pos('"', S);
  if I = 0 then Exit;
  S := Copy(S, I + 1, Length(S));
  I := Pos('"', S);
  if I > 0 then Result := Copy(S, 1, I - 1);
end;

procedure InitializeWizard();
begin
  FolderPage := CreateInputDirPage(wpWelcome, CustomMessage('FolderTitle'), CustomMessage('FolderSub'), CustomMessage('FolderText'), False, '');
  FolderPage.Add(CustomMessage('FolderLabel'));
  FolderPage.Values[0] := KnownProject();
  if FolderPage.Values[0] = '' then FolderPage.Values[0] := ExpandConstant('{%USERPROFILE}\MCP');
  DevPage := CreateInputQueryPage(FolderPage.ID, CustomMessage('DevTitle'), CustomMessage('DevSub'), CustomMessage('DevText'));
  DevPage.Add(CustomMessage('DevLabel'), False);
  DevPage.Values[0] := ExpandConstant('{param:GELISTIRICI|}');
end;

function Inside(P, Dir: String): Boolean;
begin
  Result := (Dir <> '') and (Pos(Lowercase(AddBackslash(Dir)), Lowercase(AddBackslash(P))) = 1);
end;

function FolderOk(P: String): Boolean;
var
  L: String;
begin
  Result := False;
  if (Length(P) < 4) or not (((P[2] = ':') and (P[3] = '\')) or (Copy(P, 1, 2) = '\\')) or (Pos('"', P) > 0) or (Pos('\..', P) > 0) then
    MsgBox(CustomMessage('FolderBad'), mbError, MB_OK)
  else if Inside(P, ExpandConstant('{win}')) or Inside(P, ExpandConstant('{commonpf64}')) or Inside(P, ExpandConstant('{commonpf32}')) then
    MsgBox(CustomMessage('FolderSystem'), mbError, MB_OK)
  else
  begin
    L := Lowercase(P);
    Result := True;
    if (Pos('\onedrive', L) > 0) or (Pos('\dropbox', L) > 0) or (Pos('\google drive', L) > 0) or (Pos('\iclouddrive', L) > 0) then
      Result := MsgBox(CustomMessage('FolderCloud'), mbConfirmation, MB_YESNO or MB_DEFBUTTON2) = IDYES;
  end;
end;

function DevOk(S: String): Boolean;
var
  I: Integer;
begin
  Result := (Length(S) >= 1) and (Length(S) <= 12);
  for I := 1 to Length(S) do
    if Pos(S[I], 'ABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789_.-') = 0 then Result := False;
  if not Result then MsgBox(CustomMessage('DevBad'), mbError, MB_OK);
end;

function NextButtonClick(CurPageID: Integer): Boolean;
begin
  Result := True;
  if WizardSilent then Exit;
  if CurPageID = FolderPage.ID then
  begin
    FolderPage.Values[0] := Tidy(FolderPage.Values[0]);
    Result := FolderOk(FolderPage.Values[0]);
    { Klasörde daha önce girilmiş bir ad varsa o gelir. }
    if Result and (DevFor <> FolderPage.Values[0]) then
    begin
      DevFor := FolderPage.Values[0];
      if KnownDeveloper(DevFor) <> '' then DevPage.Values[0] := KnownDeveloper(DevFor);
    end;
  end
  else if CurPageID = DevPage.ID then
  begin
    DevPage.Values[0] := Uppercase(Trim(DevPage.Values[0]));
    Result := DevOk(DevPage.Values[0]);
  end;
end;

function UpdateReadyMemo(Space, NewLine, MemoUserInfoInfo, MemoDirInfo, MemoTypeInfo, MemoComponentsInfo, MemoGroupInfo, MemoTasksInfo: String): String;
begin
  Result := CustomMessage('MemoProgram') + NewLine + Space + ExpandConstant('{app}') + NewLine + NewLine +
    CustomMessage('MemoFolder') + NewLine + Space + FolderPage.Values[0] + NewLine + NewLine +
    CustomMessage('MemoDev') + NewLine + Space + DevPage.Values[0];
  if MemoTasksInfo <> '' then Result := Result + NewLine + NewLine + MemoTasksInfo;
end;

function WantsTools(): Boolean;
begin
  Result := not WizardSilent and WizardIsTaskSelected('gerekenler');
end;

{ Kokpit'in penceresi WebView2 ile çizilir. Windows 11'de hazırdır, bazı Windows 10'larda yoktur. }
function HasWebView(): Boolean;
var
  Key, V: String;
begin
  Key := 'Microsoft\EdgeUpdate\Clients\{F3017226-FE2A-4295-8BDF-00C3A9A7E4C5}';
  Result := (RegQueryStringValue(HKLM32, 'SOFTWARE\' + Key, 'pv', V) and (V <> '') and (V <> '0.0.0.0'))
    or (RegQueryStringValue(HKCU, 'Software\' + Key, 'pv', V) and (V <> '') and (V <> '0.0.0.0'));
end;

procedure InstallWebView();
var
  Code: Integer;
begin
  if HasWebView() then Exit;
  WizardForm.StatusLabel.Caption := CustomMessage('WebViewStep');
  try
    DownloadTemporaryFile('https://go.microsoft.com/fwlink/p/?LinkId=2124703', 'webview2.exe', '', nil);
    Exec(ExpandConstant('{tmp}\webview2.exe'), '/silent /install', '', SW_HIDE, ewWaitUntilTerminated, Code);
  except
    Log(GetExceptionMessage);
  end;
  if not HasWebView() then MsgBox(CustomMessage('WebViewFailed'), mbError, MB_OK);
end;

{ Klasörü Kokpit hazırlar; yönetici olarak değil, kurulumu başlatan kullanıcı olarak. }
procedure CurStepChanged(CurStep: TSetupStep);
var
  Folder, Args: String;
  Code: Integer;
begin
  if CurStep <> ssPostInstall then Exit;
  if WantsTools() then InstallWebView();
  if WizardSilent then Folder := Tidy(ExpandConstant('{param:PROJE|}')) else Folder := FolderPage.Values[0];
  if Folder = '' then Exit;
  Args := '--kur "' + Folder + '"';
  if DevPage.Values[0] <> '' then Args := Args + ' "' + DevPage.Values[0] + '"';
  if WantsTools() then Args := Args + ' --gerekenler';
  if not ExecAsOriginalUser(ExpandConstant('{app}\Kokpit.exe'), Args, '', SW_HIDE, ewWaitUntilTerminated, Code) or (Code <> 0) then
    SuppressibleMsgBox(CustomMessage('PrepareFailed'), mbError, MB_OK, IDOK);
end;
