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
with sync_playwright()as p:
 b=p.chromium.launch(headless=True);ctx=b.new_context(viewport={'width':808,'height':808});errors=[]
 def serve(route):
  if urlparse(route.request.url).path=='/test.wav':route.fulfill(body=WAV,content_type='audio/wav');return
  f=(ROOT/'dist'/(urlparse(route.request.url).path.lstrip('/')or'index.html')).resolve()
  if not f.is_relative_to((ROOT/'dist').resolve())or not f.is_file():route.fulfill(status=404);return
  route.fulfill(body=f.read_bytes(),content_type='text/javascript'if f.suffix=='.js'else mimetypes.guess_type(f)[0]or'application/octet-stream')
 ctx.route('**/*',serve);page=ctx.new_page();page.on('pageerror',lambda e:errors.append(str(e)));page.add_init_script(MOCK+EXTRA+INIT+ENTITIES);page.goto('https://hutch.test/');page.set_default_timeout(6000)
 nav=page.get_by_role('navigation',name='주 탐색');nav.get_by_role('button',name='앨범',exact=True).click();expect(page.locator('.entity-card')).to_have_count(2);expect(page.locator('.status')).to_contain_text('2개 앨범');expect(page.locator('.card-art img').first).to_be_visible();page.screenshot(path=str(OUT/'albums-dos.png'))
 page.locator('.entity-open').first.click();expect(page.locator('.entity-detail')).to_be_visible();expect(page.locator('.entity-tracks [data-track-id]')).to_have_count(2);expect(page.locator('.issues')).to_contain_text('트랙 번호 중복');expect(page.locator('.related-albums')).to_contain_text('Second')
 header=page.locator('.songs>header').bounding_box();left_header=page.locator('.info>header').bounding_box();assert header['y']==left_header['y']and header['height']==left_header['height']==32;assert abs(page.locator('.info').bounding_box()['width']/page.locator('.entity-detail').bounding_box()['width']-.4)<.001
 page.get_by_role('button',name='전체 재생',exact=True).click();expect(page.locator('.play-all')).to_have_attribute('aria-label','일시정지');page.get_by_role('button',name='재생 대기열',exact=True).click();expect(page.locator('.queue header')).to_contain_text('2');page.get_by_role('button',name='재생 대기열',exact=True).click()
 row=page.locator('.entity-tracks [data-track-id]').first;row.focus();page.keyboard.press('F2');expect(page.locator('.inline-editor')).to_be_visible();assert page.locator('.inline-editor').bounding_box()['height']==144;page.get_by_role('button',name='메타데이터 닫기',exact=True).click();expect(page.locator('.inline-editor')).not_to_be_visible();page.screenshot(path=str(OUT/'album-detail-dos.png'))
 page.get_by_role('button',name='목록으로 돌아가기',exact=True).click();expect(page.locator('.entity-card')).to_have_count(2);nav.get_by_role('button',name='아티스트',exact=True).click();expect(page.locator('.entity-card')).to_have_count(2);page.locator('.entity-open').first.click();expect(page.locator('.entity-tracks [data-track-id]')).to_have_count(3);expect(page.locator('.related-albums h2')).to_have_text('디스코그래피');expect(page.locator('.track-art-cell')).to_have_count(3);page.screenshot(path=str(OUT/'artist-detail-dos.png'))
 page.locator('.related-albums button').first.click();expect(nav.get_by_role('button',name='앨범',exact=True)).to_have_attribute('aria-current','page');expect(page.locator('.info h1')).to_have_text('First');page.get_by_role('button',name='일괄 편집',exact=True).click();expect(page.locator('.inline-editor')).to_contain_text('다중 메타데이터 편집 · 2곡');page.get_by_role('button',name='메타데이터 닫기',exact=True).click()
 page.get_by_role('button',name='목록으로 돌아가기',exact=True).click();page.keyboard.press('Control+f');page.get_by_role('textbox',name='검색 또는 URL 입력').fill('Second');expect(page.locator('.entity-card')).to_have_count(0);expect(page.locator('.files [data-track-id]')).to_have_count(1);expect(page.locator('.files')).to_contain_text('Second')
 assert page.evaluate('document.documentElement.scrollWidth<=innerWidth');assert not errors,errors;print('PASS: 앨범/아티스트 목록·검색·4:6 상세·정보/재생 헤더 정렬·범위 큐·단일/일괄 편집·디스코그래피→앨범 이동');b.close()
