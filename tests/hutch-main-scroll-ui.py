"""하단 고정 6행 편집기와 목록 좌표 안정성을 검사한다."""
from pathlib import Path
from urllib.parse import urlparse
import ast,mimetypes
from playwright.sync_api import sync_playwright,expect
ROOT=Path('C:/WorkSpace/hutch');OUT=ROOT/'tests/hutch-scroll-consistency-qa';OUT.mkdir(exist_ok=True)
def constant(file,name):
 tree=ast.parse((ROOT/'tests'/file).read_text(encoding='utf8'));return next(ast.literal_eval(n.value)for n in tree.body if isinstance(n,ast.Assign)and any(isinstance(x,ast.Name)and x.id==name for x in n.targets))
MOCK=constant('hutch-integrations-ui.py','MOCK');EXTRA=constant('hutch-editor-ui.py','EXTRA');INIT=constant('hutch-inline-ui.py','INIT')

import json
BULK=constant('hutch-selection-ui.py','BULK')
PAGES=r"""
const pagesCall=window.__TAURI_INTERNALS__.invoke;
window.__TAURI_INTERNALS__.invoke=async(cmd,args={})=>{
 if(cmd==='entity_list')return Array.from({length:120},(_,i)=>({key:args.kind+i,name:(args.kind==='album'?'Album ':'Artist ')+String(i).padStart(3,'0'),artist:'Artist',year:2026,count:500,durationMs:1000,coverIds:[]}));
 if(cmd==='entity_detail')return {entity:{key:args.key,name:'Selected',artist:'Artist',year:2026,count:500,durationMs:1000,coverIds:[]},ids:window.__tracks.slice(0,500).map(t=>t.id),related:Array.from({length:60},(_,i)=>({key:'related'+i,name:'Related '+i,artist:'Artist',year:2026,count:1,durationMs:1000,coverIds:[]})),warnings:[]};
 if(cmd==='player_cover')return null;
 if(cmd==='history_commits')return Array.from({length:30},(_,i)=>({commitId:'commit'+i,created:1,direction:'편집',tracks:2,changes:200,pending:0}));
 if(cmd==='history_changes')return Array.from({length:200},(_,i)=>({id:'change'+i,trackId:'file0',fileName:'Track.mp3',before:{description:'Before'},after:{description:'After'},state:'완료',error:''}));
 if(cmd==='history_conflicts')return [{id:'file0',fileName:'Conflict.mp3',base:{description:'Long description '.repeat(500)},db:{description:'DB'},file:{description:'FS'}}];
 return pagesCall(cmd,args);
};
"""
report=[]
with sync_playwright()as p:
 b=p.chromium.launch(headless=True)
 for width,height in [(808,808),(808,700),(680,650)]:
  ctx=b.new_context(viewport={'width':width,'height':height});errors=[]
  def serve(route):
   f=(ROOT/'dist'/(urlparse(route.request.url).path.lstrip('/')or'index.html')).resolve()
   if not f.is_relative_to((ROOT/'dist').resolve())or not f.is_file():route.fulfill(status=404);return
   route.fulfill(body=f.read_bytes(),content_type='text/javascript'if f.suffix=='.js'else mimetypes.guess_type(f)[0]or'application/octet-stream')
  ctx.route('**/*',serve);page=ctx.new_page();page.on('pageerror',lambda e:errors.append(str(e)));page.add_init_script(MOCK+EXTRA+INIT+BULK+PAGES);page.goto('https://hutch.test/');page.set_default_timeout(6000);nav=page.get_by_role('navigation',name='주 탐색')
  def painted():page.evaluate('()=>new Promise(r=>requestAnimationFrame(()=>requestAnimationFrame(r)))')
  baseline=None
  def inspect(label,viewport):
   global baseline
   rail=page.get_by_role('scrollbar',name=label,exact=True);expect(rail).to_be_visible();painted();box=rail.bounding_box()
   if baseline is None:baseline=box
   assert all(abs(box[k]-baseline[k])<.02 for k in ['x','y','width','height']),(label,box,baseline)
   assert page.locator(viewport).evaluate('(e)=>getComputedStyle(e).scrollbarWidth')=='none',label
   assert rail.evaluate('(e)=>getComputedStyle(e).outlineStyle')=='none';rail.click();expect(rail).not_to_be_focused();assert page.locator(viewport).evaluate('(e)=>e.scrollTop>0'),label
   report.append({'viewport':[width,height],'label':label,'rail':box,'nativeHidden':True,'mouseFocus':False})
  expect(page.locator('[data-track-id]')).to_have_count(200);inspect('로컬 파일 목록 위치','.table-scroll');page.locator('.table-scroll').evaluate('(e)=>e.scrollTop=0');expect(page.locator('[data-track-id="file0"]')).to_be_attached();page.locator('[data-track-id="file0"]').focus();page.keyboard.press('F2');inspect('로컬 파일 목록 위치','.table-scroll');page.get_by_role('button',name='메타데이터 닫기',exact=True).click()
  for tab,label in [('앨범','앨범 목록 위치'),('아티스트','아티스트 목록 위치')]:
   nav.get_by_role('button',name=tab,exact=True).click();expect(page.locator('.entity-card')).to_have_count(120);inspect(label,'.entity-grid');page.locator('.entity-grid').evaluate('(e)=>e.scrollTop=0');page.locator('.entity-open').first.click();expect(page.locator('.entity-tracks [data-track-id]')).to_have_count(200);inspect('상세 곡 목록 위치','.track-scroll')
   info=page.locator('.info-scroll');page.wait_for_function("document.querySelector('.info-scroll').dataset.scrollDown==='true'");assert info.evaluate('(e)=>getComputedStyle(e).scrollbarWidth')=='none';info.evaluate('(e)=>e.scrollTop=100');painted();assert info.get_attribute('data-scroll-up')=='true'and info.get_attribute('data-scroll-down')=='true';assert info.evaluate('(e)=>getComputedStyle(e).maskImage')!='none'
   info.evaluate('(e)=>e.scrollTop=e.scrollHeight');painted();assert info.get_attribute('data-scroll-down')=='false'
  nav.get_by_role('button',name='이력',exact=True).click();expect(page.locator('.history-page aside[aria-label="작업 목록"]>button')).to_have_count(30);inspect('이력 내용 위치','.detail-scroll');aside=page.locator('.history-page aside[aria-label="작업 목록"]');assert aside.evaluate('(e)=>getComputedStyle(e).scrollbarWidth')=='none';page.get_by_role('button',name='미해결 충돌',exact=True).click();inspect('충돌 내용 위치','.detail-scroll')
  page.get_by_role('button',name='환경설정',exact=True).click();expect(page.locator('.settings-content')).to_be_visible();page.locator('.settings-content main').evaluate('(e)=>{for(let i=0;i<100;i++){const p=document.createElement("p");p.textContent="설정 항목 "+i;e.append(p)}}');inspect('설정 내용 위치','.settings-content main')
  assert not errors,errors;assert page.evaluate('document.documentElement.scrollWidth<=innerWidth');page.screenshot(path=str(OUT/f'settings-{width}-{height}.png'));ctx.close()
 b.close()
(OUT/'measurements.json').write_text(json.dumps(report,ensure_ascii=False,indent=2),encoding='utf8');print('PASS:',len(report),'화면 상태: 공통 스크롤바 XY·크기 일치·기본 바 숨김·포커스 테두리 없음·실제 스크롤·보조 영역 방향별 흐림')
