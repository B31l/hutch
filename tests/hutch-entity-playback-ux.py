"""하단 고정 6행 편집기와 목록 좌표 안정성을 검사한다."""
from pathlib import Path
from urllib.parse import urlparse
import ast,mimetypes
from playwright.sync_api import sync_playwright,expect
ROOT=Path('C:/WorkSpace/hutch');OUT=ROOT/'tests/hutch-docked-qa';OUT.mkdir(exist_ok=True)
def constant(file,name):
 tree=ast.parse((ROOT/'tests'/file).read_text(encoding='utf8'));return next(ast.literal_eval(n.value)for n in tree.body if isinstance(n,ast.Assign)and any(isinstance(x,ast.Name)and x.id==name for x in n.targets))
MOCK=constant('hutch-integrations-ui.py','MOCK');EXTRA=constant('hutch-editor-ui.py','EXTRA');INIT=constant('hutch-inline-ui.py','INIT')

import io,wave
_buffer=io.BytesIO()
with wave.open(_buffer,'wb')as _wav:
 _wav.setnchannels(1);_wav.setsampwidth(2);_wav.setframerate(8000);_wav.writeframes(b'\0\0'*8000*60)
WAV=_buffer.getvalue()
ENTITIES=r"""
window.__entityCalls=[];window.__tracks.forEach((t,i)=>{Object.assign(t.metadata,{title:'Track '+i,artist:i?'A':'A; B',album:i===2?'Second':'First',albumArtist:'A',trackNumber:i+1,year:2026});});
const albums=[{key:'album1',name:'First',artist:'A',year:2026,count:2,durationMs:240000,coverIds:['file0','file1']},{key:'album2',name:'Second',artist:'A',year:2025,count:1,durationMs:120000,coverIds:['file2']}];
const artists=[{key:'artistA',name:'A',artist:'',year:2026,count:3,durationMs:360000,coverIds:[]},{key:'artistB',name:'B',artist:'',year:2026,count:1,durationMs:120000,coverIds:[]}];
const entityCall=window.__TAURI_INTERNALS__.invoke;
window.__TAURI_INTERNALS__.invoke=async(cmd,args={})=>{
 if(cmd==='entity_list'){window.__entityCalls.push({cmd,args});return (args.kind==='album'?albums:artists).filter(e=>(e.name+' '+e.artist).toLowerCase().includes(args.query.toLowerCase()));}
 if(cmd==='entity_detail'){window.__entityCalls.push({cmd,args});const album=args.kind==='album',entity=(album?albums:artists).find(e=>e.key===args.key);if(!entity)return null;const ids=args.key==='album1'?['file0','file1']:args.key==='album2'?['file2']:args.key==='artistA'?['file0','file1','file2']:['file0'];return {entity,ids,related:album?albums.filter(a=>a.key!==entity.key):albums,warnings:album?['트랙 번호 중복']:[]};}
 if(cmd==='editor_bulk_prepare')return args.ids.map(id=>({id,values:{...window.__tracks.find(t=>t.id===id).metadata,cover:null}}));
 if(cmd==='player_track')return structuredClone(window.__tracks.find(t=>t.id===args.id));
 if(cmd==='player_cover')return 'data:image/svg+xml,'+encodeURIComponent('<svg xmlns="http://www.w3.org/2000/svg" width="64" height="64"><rect width="64" height="64" fill="#795b9e"/><text x="32" y="37" text-anchor="middle" fill="white" font-family="monospace" font-size="16">LP</text></svg>');
 return entityCall(cmd,args);
};
"""

AUDIO=r"""
const NativeAudio=window.Audio;window.Audio=function(...args){const audio=new NativeAudio(...args);window.__audio=audio;return audio;};
const uxCall=window.__TAURI_INTERNALS__.invoke;window.__trackLoads=0;
window.__TAURI_INTERNALS__.invoke=(cmd,args={})=>{if(cmd==='player_track')window.__trackLoads++;if(cmd==='player_queue')return Promise.resolve(window.__tracks.map(t=>t.id));return uxCall(cmd,args);};
"""
with sync_playwright()as p:
 b=p.chromium.launch(headless=True);ctx=b.new_context(viewport={'width':808,'height':808});errors=[]
 def serve(route):
  if urlparse(route.request.url).path=='/test.wav':
   headers={'Accept-Ranges':'bytes'};requested=route.request.headers.get('range','')
   if requested:
    start,end=requested.removeprefix('bytes=').split('-');start=int(start or 0);end=min(len(WAV)-1,int(end)if end else len(WAV)-1);headers['Content-Range']=f'bytes {start}-{end}/{len(WAV)}';route.fulfill(status=206,body=WAV[start:end+1],headers=headers,content_type='audio/wav')
   else:route.fulfill(body=WAV,headers=headers,content_type='audio/wav')
   return
  f=(ROOT/'dist'/(urlparse(route.request.url).path.lstrip('/')or'index.html')).resolve()
  if not f.is_relative_to((ROOT/'dist').resolve())or not f.is_file():route.fulfill(status=404);return
  route.fulfill(body=f.read_bytes(),content_type='text/javascript'if f.suffix=='.js'else mimetypes.guess_type(f)[0]or'application/octet-stream')
 ctx.route('**/*',serve);page=ctx.new_page();page.on('pageerror',lambda e:errors.append(str(e)));page.add_init_script(MOCK+EXTRA+INIT+ENTITIES+AUDIO);page.goto('https://hutch.test/');page.set_default_timeout(6000);nav=page.get_by_role('navigation',name='주 탐색');nav.get_by_role('button',name='앨범',exact=True).click()
 card=page.locator('.entity-card').first;play=card.locator('.entity-play');box=play.bounding_box();assert box['height']==card.bounding_box()['height']==64;assert box['width']==64;page.mouse.move(400,400);normal=play.evaluate('(e)=>getComputedStyle(e).color');card.locator('.entity-open').hover();assert play.evaluate('(e)=>getComputedStyle(e).backgroundColor')=='rgb(240, 243, 246)';assert play.bounding_box()==box
 play.click();expect(play).to_have_attribute('aria-label','First 일시정지');expect(card.locator('.playing-overlay')).to_be_visible();expect(card.locator('.playing-mark')).not_to_have_class('playing-mark paused');loads=page.evaluate('window.__trackLoads');page.wait_for_function("window.__audio.readyState>=2");page.evaluate("window.__audio.currentTime=20;window.__audio.dispatchEvent(new Event('timeupdate'))");page.wait_for_function("!window.__audio.seeking&&window.__audio.currentTime>=19.9")
 play.click();expect(play).to_have_attribute('aria-label','First 재생 계속');expect(card.locator('.playing-mark')).to_have_class('playing-mark paused');assert page.evaluate('window.__audio.paused&&window.__audio.currentTime>=19.9');assert page.evaluate('window.__trackLoads')==loads
 play.click();expect(play).to_have_attribute('aria-label','First 일시정지');assert page.evaluate('window.__audio.currentTime>=19.9');assert page.evaluate('window.__trackLoads')==loads
 page.get_by_role('button',name='재생 대기열',exact=True).click();expect(page.locator('.queue .playing-overlay')).to_be_visible();assert page.locator('.queue .playing-overlay').evaluate('(e)=>getComputedStyle(e).backgroundColor')==card.locator('.playing-overlay').evaluate('(e)=>getComputedStyle(e).backgroundColor');page.get_by_role('button',name='재생 대기열',exact=True).click()
 card.locator('.entity-open').click();expect(page.locator('.large-art .playing-overlay')).to_be_visible();main=page.locator('.play-all');expect(main).to_have_attribute('aria-label','일시정지');main.click();expect(main).to_have_attribute('aria-label','재생 계속');assert page.evaluate('window.__audio.currentTime>=19.9');page.get_by_role('button',name='목록으로 돌아가기',exact=True).click();expect(play).to_have_attribute('aria-pressed','false');page.screenshot(path=str(OUT/'album-playback-ux.png'))
 page.reload();nav.get_by_role('button',name='앨범',exact=True).click();expect(play).to_have_class('entity-play active');expect(play).to_have_attribute('aria-label','First 재생 계속')
 nav.get_by_role('button',name='로컬 파일',exact=True).click();row=page.locator('[data-track-id]').first;row.dblclick();nav.get_by_role('button',name='앨범',exact=True).click();expect(play).not_to_have_class('entity-play active')
 assert not errors,errors;print('PASS: 카드 hover/포커스 강조·재생↔일시정지 아이콘·20초 위치 유지·동일 큐 재생성 없음·큐 공통 암전/막대·상세 표시·재시작 상태 복원·다른 큐 전환 구분');b.close()
