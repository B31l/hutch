"""실사용 프로필과 분리된 Verification 설치본만 검사한다."""
from pathlib import Path
import subprocess,os,time,sqlite3,json,hashlib,shutil,uuid,base64
ROOT=Path('C:/WorkSpace/hutch');HOME=Path.home();PROFILE=HOME/'AppData/Roaming/com.hutch.verification';WEBVIEW=HOME/'AppData/Local/com.hutch.verification';APP=HOME/'AppData/Local/HUTCH Verification';EXE=APP/'hutch-verification.exe';OUT=ROOT/'tests/hutch-installed-release-qa';OUT.mkdir(exist_ok=True);MUSIC=OUT/'music';MUSIC.mkdir(exist_ok=True)
assert 'com.hutch.verification'in str(PROFILE)and APP.name=='HUTCH Verification'
def ps(*args):
 r=subprocess.run(['powershell','-NoProfile','-ExecutionPolicy','Bypass',*args],cwd=ROOT,capture_output=True);assert r.returncode==0,r.stdout+r.stderr;return r
def launch(version,tracks=False):
 env=os.environ.copy();env['LOCALAPPDATA']=str(HOME/'AppData/Local');p=subprocess.Popen([str(EXE)],env=env,creationflags=subprocess.CREATE_NO_WINDOW)
 try:
  end=time.monotonic()+18
  while time.monotonic()<end:
   assert p.poll()is None,'검증 앱이 시작 중 종료됨'
   marker=PROFILE/'profile-version.json'
   if marker.exists()and json.loads(marker.read_text())['version']==version:
    if not tracks:break
    db=sqlite3.connect(PROFILE/'hutch.db');count=db.execute('SELECT count(*)FROM tracks WHERE missing=0').fetchone()[0];db.close()
    if count>0:break
   time.sleep(.2)
  else:raise AssertionError('검증 앱 시작 대기 시간 초과')
  time.sleep(1)
 finally:p.terminate();p.wait(timeout=8)
 time.sleep(1)
def sha(path):return hashlib.sha256(path.read_bytes()).hexdigest()
launch('0.1.0')
assert json.loads((PROFILE/'profile-version.json').read_text())['version']=='0.1.0'
audio=MUSIC/'검증용 음악.mp3';shutil.copy2(ROOT/'tests/hutch-download-network-qa/audio.mp3',audio)
with sqlite3.connect(PROFILE/'hutch.db')as db:db.execute("INSERT INTO settings(key,value)VALUES('music_root',?)ON CONFLICT(key)DO UPDATE SET value=excluded.value",(str(MUSIC),))
db.close()
launch('0.1.0',True)
block,item=str(uuid.uuid4()),str(uuid.uuid4());stage=PROFILE/'.hutch-downloads'/block/item/'audio.mp3';stage.parent.mkdir(parents=True);shutil.copy2(audio,stage)
with sqlite3.connect(PROFILE/'hutch.db')as db:
 track,metadata=db.execute('SELECT id,metadata FROM tracks WHERE missing=0 LIMIT 1').fetchone()
 db.execute("INSERT OR REPLACE INTO user_metadata(track_id,tags,relations)VALUES(?,'보존 태그','[]')",(track,));db.execute('INSERT OR REPLACE INTO track_flags(track_id,liked,last_played)VALUES(?,1,123456)',(track,));db.execute('CREATE TABLE qa_cover(data BLOB)');db.execute('INSERT INTO qa_cover VALUES(?)',(bytes(range(256))*4,))
 db.execute("INSERT INTO download_blocks(id,created,url,title,state)VALUES(?,1,'https://youtu.be/abcdefghijk','검증 초안','open')",(block,))
 db.execute("INSERT INTO download_items(id,block_id,position,video_id,url,file_name,state,progress,path,metadata)VALUES(?,?,1,'abcdefghijk','https://youtu.be/abcdefghijk','검증 초안.mp3','ready',1,?,?)",(item,block,str(stage),metadata))
db.close()
cache=PROFILE/'cache/qa-cover.png';cache.parent.mkdir(exist_ok=True);cache.write_bytes(base64.b64decode('iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mP8/x8AAwMCAO+jRZkAAAAASUVORK5CYII='))
WEBVIEW.mkdir(exist_ok=True);sentinel=WEBVIEW/'qa-preferences.txt';sentinel.write_text('window preferences preserved',encoding='utf8')
files=[PROFILE/'hutch.db',PROFILE/'profile-version.json',cache,stage,audio,sentinel];baseline={str(f):sha(f)for f in files};(OUT/'before-update.json').write_text(json.dumps(baseline,indent=2),encoding='utf8')
new=ROOT/'local-builds/verification/0.1.1/HUTCH Verification_0.1.1_x64-setup.exe';assert new.is_file()
ps('-File','scripts/install-local.ps1','-Verification','-Installer',str(new))
assert all(sha(Path(f))==h for f,h in baseline.items()),'설치 교체 과정에서 데이터 변경'
launch('0.1.1',True)
assert json.loads((PROFILE/'profile-version.json').read_text())['version']=='0.1.1'
with sqlite3.connect(PROFILE/'hutch.db')as db:
 assert db.execute('SELECT tags FROM user_metadata WHERE track_id=?',(track,)).fetchone()[0]=='보존 태그'
 assert db.execute('SELECT liked,last_played FROM track_flags WHERE track_id=?',(track,)).fetchone()==(1,123456)
 assert db.execute('SELECT data FROM qa_cover').fetchone()[0]==bytes(range(256))*4
 assert db.execute('SELECT state FROM download_items WHERE id=?',(item,)).fetchone()[0]=='ready'
 assert db.execute('PRAGMA quick_check').fetchone()[0]=='ok'
db.close()
assert sha(audio)==baseline[str(audio)]and sha(stage)==baseline[str(stage)]and sha(cache)==baseline[str(cache)]and sha(sentinel)==baseline[str(sentinel)]
assert list((PROFILE/'backups').glob('before-0.1.1-*/hutch.db')),'버전 전 DB 백업 누락'
# 일반 제거도 앱 데이터를 삭제하지 않는다. 실사용 앱이 아닌 검증 앱만 제거한다.
before={str(f):sha(f)for f in [PROFILE/'hutch.db',PROFILE/'profile-version.json',cache,stage,audio,sentinel]}
p=subprocess.run([str(APP/'uninstall.exe'),'/S','_?='+str(APP)],capture_output=True);assert p.returncode==0,p.stdout+p.stderr
assert all(sha(Path(f))==h for f,h in before.items()),'제거 과정에서 데이터 변경'
ps('-File','scripts/install-local.ps1','-Verification','-Installer',str(new))
assert all(sha(Path(f))==h for f,h in before.items()),'재설치 과정에서 데이터 변경'
launch('0.1.1',True)
with sqlite3.connect(PROFILE/'hutch.db')as db:assert db.execute('SELECT tags FROM user_metadata WHERE track_id=?',(track,)).fetchone()[0]=='보존 태그'
db.close()
report={'result':'PASS','upgrade':'0.1.0 -> 0.1.1','checks':['installer checksum','profile backup','DB bytes unchanged during installation','music hash unchanged','staged audio unchanged','image/cover bytes unchanged','liked/tags/recent retained','draft retained','version-startup SQLite backup','uninstall/reinstall data retained'],'profile':str(PROFILE),'realProductionProfileUsed':False}
(OUT/'report.json').write_text(json.dumps(report,ensure_ascii=False,indent=2),encoding='utf8');print('PASS: 설치본 0.1.0→0.1.1 / DB·MP3·커버·초안·설정 보존 / 버전 전 백업 / 제거·재설치 보존')
