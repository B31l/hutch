from pathlib import Path
import subprocess,sqlite3,uuid,json,shutil
ROOT=Path('C:/WorkSpace/hutch');OUT=ROOT/'tests/hutch-local-workflow-qa';OUT.mkdir(exist_ok=True)
case=OUT/str(uuid.uuid4());source=case/'profile';source.mkdir(parents=True)
db=sqlite3.connect(source/'hutch.db');db.executescript("CREATE TABLE fixture(value TEXT,cover BLOB);INSERT INTO fixture VALUES('preserved',X'01020304');");db.close()
(source/'images').mkdir();(source/'images/artist.bin').write_bytes(bytes(range(256)))
(source/'.hutch-downloads').mkdir();(source/'.hutch-downloads/staged.mp3').write_bytes(b'qa-staged-audio')
(source/'tools').mkdir();(source/'tools/tool.exe').write_bytes(b'reinstallable')
script=case/'test.ps1';script.write_text('''$ErrorActionPreference='Stop'
. 'C:/WorkSpace/hutch/scripts/profile-backup-core.ps1'
$source=$PSScriptRoot+'/profile';$snapshot=$PSScriptRoot+'/snapshot'
New-HutchSnapshot -Root $source -Destination $snapshot -Identifier 'com.hutch.test'
$null=Test-HutchSnapshot -Source $snapshot -Identifier 'com.hutch.test'
if(Test-Path -LiteralPath ($snapshot+'/data/tools/tool.exe')){throw '도구는 백업에서 제외해야 합니다.'}
if(!(Test-Path -LiteralPath ($snapshot+'/data/.hutch-downloads/staged.mp3'))){throw '다운로드 초안 누락'}
[IO.File]::WriteAllText($source+'/images/artist.bin','changed')
Restore-HutchSnapshot -Root $source -Source $snapshot -Identifier 'com.hutch.test'
if((Get-HutchFileHash ($source+'/images/artist.bin')).Hash -ne (Get-HutchFileHash ($snapshot+'/data/images/artist.bin')).Hash){throw '이미지 복원 실패'}
$before=(Get-HutchFileHash ($source+'/hutch.db')).Hash
[IO.File]::AppendAllText($snapshot+'/data/hutch.db','corrupt')
$rejected=$false;try{Restore-HutchSnapshot -Root $source -Source $snapshot -Identifier 'com.hutch.test'}catch{$rejected=$true}
if(!$rejected){throw '손상된 백업을 허용했습니다.'}
if((Get-HutchFileHash ($source+'/hutch.db')).Hash -ne $before){throw '손상 백업 거부 시 원본 변경'}
Write-Output 'PASS: DB/이미지/다운로드 초안 백업·복원 / 손상 거부 / 현재 데이터 보존'
''',encoding='utf-8-sig')
result=subprocess.run(['powershell','-NoProfile','-ExecutionPolicy','Bypass','-File',str(script)],capture_output=True);assert result.returncode==0,result.stdout+result.stderr
assert sqlite3.connect(source/'hutch.db').execute('SELECT value,hex(cover)FROM fixture').fetchone()==('preserved','01020304')
# 버전 변경은 격리된 프로젝트 사본에서만 수행한다.
project=case/'project';(project/'scripts').mkdir(parents=True);(project/'src-tauri').mkdir()
for relative in ['package.json','src-tauri/tauri.conf.json','src-tauri/Cargo.toml','src-tauri/Cargo.lock','scripts/set-version.ps1','scripts/build-local.ps1','scripts/profile-backup-core.ps1']:shutil.copy2(ROOT/relative,project/relative)
result=subprocess.run(['powershell','-NoProfile','-ExecutionPolicy','Bypass','-File',str(project/'scripts/set-version.ps1'),'-Version','0.1.1'],capture_output=True);assert result.returncode==0,result.stdout+result.stderr
assert json.loads((project/'package.json').read_text(encoding='utf8'))['version']=='0.1.1'
lock=(project/'src-tauri/Cargo.lock').read_text();assert 'name = "hutch"\nversion = "0.1.1"'in lock
before=(project/'package.json').read_bytes();result=subprocess.run(['powershell','-NoProfile','-ExecutionPolicy','Bypass','-File',str(project/'scripts/set-version.ps1'),'-Version','invalid'],capture_output=True);assert result.returncode!=0;assert(project/'package.json').read_bytes()==before
release=project/'local-builds/production/0.1.1';release.mkdir(parents=True);(release/'local-release.json').write_text('{}')
result=subprocess.run(['powershell','-NoProfile','-ExecutionPolicy','Bypass','-File',str(project/'scripts/build-local.ps1'),'-SkipTests'],capture_output=True);assert result.returncode!=0
template=(ROOT/'src-tauri/installer/installer.nsi').read_text(encoding='utf8');assert 'DeleteAppDataCheckbox'not in template;assert 'RmDir /r "$APPDATA'not in template
print('PASS: DB·이미지·초안 체크섬 백업/복구·손상 거부·격리 버전 변경/Cargo.lock·잘못된 버전 거부·완료 후보 덮어쓰기 차단·제거 시 데이터 보존')
