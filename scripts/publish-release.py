"""로컬 검증 설치본을 GitHub 릴리스로 배포한다. 자격증명과 서명 개인키는 업로드하지 않는다."""
from pathlib import Path
import argparse,hashlib,json,subprocess,urllib.request,urllib.error,urllib.parse,datetime
ROOT=Path(__file__).resolve().parent.parent
REPO='B31l/hutch'
def git(*args):return subprocess.check_output(['git',*args],cwd=ROOT,text=True).strip()
def main():
 p=argparse.ArgumentParser();p.add_argument('--lts',action='store_true');p.add_argument('--draft',action='store_true');p.add_argument('--prepare-only',action='store_true');a=p.parse_args()
 version=json.loads((ROOT/'package.json').read_text(encoding='utf8'))['version'];folder=ROOT/'local-builds/production'/version
 manifest=json.loads((folder/'local-release.json').read_text(encoding='utf8'));installer=folder/manifest['installer'];sig=installer.with_name(installer.name+'.sig')
 if manifest['identifier']!='com.hutch.app' or manifest['version']!=version:raise RuntimeError('실사용 버전이 일치하지 않습니다.')
 if hashlib.sha256(installer.read_bytes()).hexdigest()!=manifest['sha256'] or not sig.is_file():raise RuntimeError('설치 파일 체크섬 또는 서명을 확인하세요.')
 notes=(ROOT/'release-notes.md').read_text(encoding='utf8').strip()
 latest={'version':version,'notes':notes,'pub_date':datetime.datetime.now(datetime.timezone.utc).isoformat(),'ltsVersion':version if a.lts else None,'platforms':{'windows-x86_64':{'url':f'https://github.com/{REPO}/releases/download/v{version}/{urllib.parse.quote(installer.name)}','signature':sig.read_text().strip()}}}
 latestfile=folder/'latest.json';latestfile.write_text(json.dumps(latest,ensure_ascii=False,indent=2),encoding='utf8')
 sums=folder/'SHA256SUMS.txt';sums.write_text(f"{manifest['sha256']}  {installer.name}\n",encoding='utf8')
 if a.prepare_only:print('릴리스 메타데이터 생성 완료:',folder);return
 if git('status','--porcelain'):raise RuntimeError('검증한 소스 변경을 커밋한 뒤 배포하세요.')
 credential=subprocess.run(['git','credential','fill'],input='protocol=https\nhost=github.com\n\n',cwd=ROOT,text=True,capture_output=True,check=True)
 values=dict(line.split('=',1)for line in credential.stdout.splitlines()if '='in line)
 token=values.get('password');assert token,'GitHub 인증이 필요합니다.'
 headers={'Authorization':'Bearer '+token,'User-Agent':'HUTCH-Release','Accept':'application/vnd.github+json','X-GitHub-Api-Version':'2022-11-28'}
 def api(path,method='GET',data=None,ctype='application/json'):
  url=path if path.startswith('https://')else 'https://api.github.com/repos/'+REPO+path
  body=json.dumps(data).encode()if isinstance(data,dict)else data
  req=urllib.request.Request(url,data=body,method=method,headers={**headers,'Content-Type':ctype})
  try:
   with urllib.request.urlopen(req,timeout=120)as response:
    payload=response.read();return json.loads(payload)if payload else None
  except urllib.error.HTTPError as e:raise RuntimeError(f'GitHub 요청 실패: {e.code} {method} {path.split("?")[0]}')from None
 # 지정하지 않은 LTS는 기존 채널의 값을 유지한다.
 if not a.lts:
  try:
   req=urllib.request.Request(f'https://github.com/{REPO}/releases/latest/download/latest.json',headers={'User-Agent':'HUTCH-Release'})
   with urllib.request.urlopen(req,timeout=20)as response:latest['ltsVersion']=json.load(response).get('ltsVersion')
  except urllib.error.HTTPError as e:
   if e.code!=404:raise
  latestfile.write_text(json.dumps(latest,ensure_ascii=False,indent=2),encoding='utf8')
 releases=api('/releases?per_page=100')
 existing=next((r for r in releases if r['tag_name']=='v'+version),None)
 if existing and not existing['draft']:raise RuntimeError('이미 배포된 버전입니다. 새 버전으로 올리세요.')
 branch=git('branch','--show-current');assert branch=='main','main에서만 배포하세요.'
 subprocess.run(['git','push','origin','main'],cwd=ROOT,check=True)
 release=existing or api('/releases','POST',{'tag_name':'v'+version,'target_commitish':git('rev-parse','HEAD'),'name':'HUTCH '+version,'body':notes,'draft':True,'prerelease':False})
 files=[installer,sig,latestfile,sums]
 for file in files:
  for asset in release.get('assets',[]):
   if asset['name']==file.name:api('/releases/assets/'+str(asset['id']),'DELETE')
  api(release['upload_url'].split('{')[0]+'?name='+urllib.parse.quote(file.name),'POST',file.read_bytes(),'application/octet-stream')
 if not a.draft:release=api('/releases/'+str(release['id']),'PATCH',{'draft':False,'make_latest':'true'})
 print(('초안 준비: 'if a.draft else '배포 완료: ')+release['html_url'])
if __name__=='__main__':main()
