"""Verification 프로필에서만 무인 설치 교체와 기존 음악/DB/이미지 보존을 검사한다."""
from pathlib import Path
import subprocess,sqlite3,json,hashlib,os,time
ROOT=Path('C:/WorkSpace/hutch');HOME=Path.home();PROFILE=HOME/'AppData/Roaming/com.hutch.verification';APP=HOME/'AppData/Local/HUTCH Verification';OUT=ROOT/'tests/hutch-update-install-qa';OUT.mkdir(exist_ok=True)
assert APP.name=='HUTCH Verification'and PROFILE.name=='com.hutch.verification'
def ps(*args):
 result=subprocess.run(['powershell','-NoProfile','-ExecutionPolicy','Bypass',*args],cwd=ROOT,capture_output=True,text=True,encoding='utf8',errors='replace',timeout=120)
 assert result.returncode==0,result.stdout+result.stderr
def hashfile(p):return hashlib.sha256(p.read_bytes()).hexdigest()
exe=APP/'hutch-verification.exe'
if not exe.exists():ps('-File','scripts/install-local.ps1','-Verification','-Installer',str(ROOT/'local-builds/verification/0.1.1/HUTCH Verification_0.1.1_x64-setup.exe'))
db=sqlite3.connect(PROFILE/'hutch.db');assert db.execute('PRAGMA quick_check').fetchone()[0]=='ok';db.close()
paths=[PROFILE/'hutch.db',PROFILE/'cache/qa-cover.png',*list((PROFILE/'.hutch-downloads').rglob('audio.mp3')),*list((ROOT/'tests/hutch-installed-release-qa/music').glob('*.mp3'))]
assert len(paths)>=4
before={str(p):hashfile(p)for p in paths}
ps('-File','scripts/install-local.ps1','-Verification','-Installer',str(ROOT/'local-builds/verification/0.1.2/HUTCH Verification_0.1.2_x64-setup.exe'))
assert all(hashfile(Path(p))==value for p,value in before.items()),'설치 과정에서 데이터 변경'
env=os.environ.copy();env['LOCALAPPDATA']=str(HOME/'AppData/Local');app=subprocess.Popen([str(exe)],env=env)
try:
 for _ in range(100):
  assert app.poll()is None,'검증 앱 실행 실패'
  if json.loads((PROFILE/'profile-version.json').read_text())['version']=='0.1.2':break
  time.sleep(.2)
 else:raise AssertionError('새 버전 실행 대기 초과')
 time.sleep(1)
finally:app.terminate();app.wait(timeout=10)
db=sqlite3.connect(PROFILE/'hutch.db');assert db.execute('PRAGMA quick_check').fetchone()[0]=='ok';assert db.execute('SELECT tags FROM user_metadata LIMIT 1').fetchone()[0]=='보존 태그';assert db.execute('SELECT data FROM qa_cover').fetchone()[0]==bytes(range(256))*4;db.close()
assert all(hashfile(Path(p))==value for p,value in before.items()if not p.endswith('hutch.db'))
ps('-Command',f"$p=Start-Process -FilePath '{APP/'uninstall.exe'}' -ArgumentList '/P' -WindowStyle Hidden -Wait -PassThru;if($p.ExitCode -ne 0){{throw '검증 앱 제거 실패'}}")
assert not exe.exists();assert (PROFILE/'hutch.db').exists()
(OUT/'report.json').write_text(json.dumps({'result':'PASS','version':'0.1.1 -> 0.1.2 (Verification)','checks':['quiet install','DB unchanged during installation','MP3/cache/staged audio hashes retained','SQLite quick_check','tags/cover blob retained','new app startup','uninstall keeps profile'],'productionProfileUsed':False},ensure_ascii=False,indent=2),encoding='utf8')
print('PASS: 무인 설치 교체 / DB·음악·이미지·초안 보존 / 새 버전 실행 / 검증 앱 제거 후 데이터 보존')
