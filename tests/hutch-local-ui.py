"""로컬 전용 화면과 큐의 모의 Tauri 통합 검사. 실사용 파일을 읽지 않는다."""
from pathlib import Path
from urllib.parse import urlparse
import ast,mimetypes
from playwright.sync_api import sync_playwright,expect
ROOT=Path('C:/WorkSpace/hutch');OUT=ROOT/'tests/hutch-local-qa';OUT.mkdir(exist_ok=True)
tree=ast.parse((ROOT/'tests/hutch-integrations-ui.py').read_text(encoding='utf8'))
MOCK=next(ast.literal_eval(n.value)for n in tree.body if isinstance(n,ast.Assign)and any(isinstance(x,ast.Name)and x.id=='MOCK'for x in n.targets))
EXTRA=r'''
window.__status.root='C:/QA';window.__status.total=100;window.__liked=[];window.__played=[];
window.__tracks=Array.from({length:100},(_,i)=>({...window.__tracks[0],id:'file'+i,fileName:'Track '+i+'.wav',metadata:{...window.__tracks[0].metadata,title:'Track '+i,sourceUrl:i===0?'https://youtu.be/abcdefghijk':''}}));
const base=window.__TAURI_INTERNALS__.invoke;
window.__TAURI_INTERNALS__.invoke=async(cmd,args={})=>{
 if(cmd==='library_likes')return [...window.__liked];
 if(cmd==='library_set_liked'){window.__calls.push({cmd,args});window.__liked=args.liked?[...new Set([...window.__liked,args.id])]:window.__liked.filter(id=>id!==args.id);window.__dispatch('hutch-flags-changed',null);return;}
 if(cmd==='library_tracks'){window.__calls.push({cmd,args});let rows=window.__tracks.filter(t=>JSON.stringify(t).toLowerCase().includes((args.query??'').toLowerCase()));if(args.kind==='liked')rows=rows.filter(t=>window.__liked.includes(t.id));if(args.kind==='recent')rows=rows.filter(t=>window.__played.includes(t.id));return structuredClone(rows.slice(args.offset??0,(args.offset??0)+201));}
 if(cmd==='player_track'){window.__calls.push({cmd,args});return structuredClone(window.__tracks.find(t=>t.id===args.id));}
 if(cmd==='player_cover'){window.__calls.push({cmd,args});return 'data:image/svg+xml,'+encodeURIComponent('<svg xmlns="http://www.w3.org/2000/svg" width="40" height="40"><rect width="40" height="40" fill="gray"/></svg>');}
 return base(cmd,args);
};
localStorage.setItem('hutch-player-v1',JSON.stringify({id:'file0',position:0,queue:window.__tracks.map(t=>t.id),info:window.__tracks[0]}));
'''
with sync_playwright()as p:
 b=p.chromium.launch(headless=True);ctx=b.new_context(viewport={'width':808,'height':808});errors=[]
 def serve(route):
  f=(ROOT/'dist'/(urlparse(route.request.url).path.lstrip('/')or'index.html')).resolve()
  if not f.is_relative_to((ROOT/'dist').resolve())or not f.is_file():route.fulfill(status=404);return
  route.fulfill(body=f.read_bytes(),content_type='text/javascript'if f.suffix=='.js'else mimetypes.guess_type(f)[0]or'application/octet-stream')
 ctx.route('**/*',serve);page=ctx.new_page();page.on('pageerror',lambda e:errors.append(str(e)));page.add_init_script(MOCK+EXTRA);page.goto('https://hutch.test/');page.set_default_timeout(5000)
 expect(page.locator('tbody tr')).to_have_count(100)
 assert page.get_by_role('button',name='YouTube',exact=True).count()==0
 assert page.locator('.workspace-nav .view-options').count()==0
 assert page.locator('.shortcut-strip .view-options button').count()==4
 assert page.get_by_role('group',name='로컬 파일 분류').get_by_role('button').count()==2
 assert page.locator('.nav-tools .text-tab').count()==0
 opts=page.locator('.view-options button').evaluate_all('els=>els.map(e=>e.getBoundingClientRect().toJSON())');assert opts[0]['x']+opts[0]['width']==opts[1]['x'];assert opts[2]['x']+opts[2]['width']==opts[3]['x']
 for label in ['앨범','아티스트','재생목록','다운로드']:expect(page.get_by_role('navigation',name='주 탐색').get_by_role('button',name=label,exact=True)).to_be_visible()
 # 검색 포커스는 1px 테두리만 바꾼다.
 page.keyboard.press('Control+f');expect(page.get_by_role('textbox')).to_be_focused()
 style=page.locator('.command').evaluate('(e)=>({outline:getComputedStyle(e).outlineStyle,border:getComputedStyle(e).borderTopWidth})');assert style=={'outline':'none','border':'1px'},style
 # 행 위 도구 열 제거 및 우클릭 메뉴 키보드 이동.
 expect(page.locator('thead th')).to_have_count(5)
 page.locator('tbody tr').first.click(button='right');menu=page.get_by_role('menu',name='곡 기능');expect(menu).to_be_visible();expect(menu.get_by_role('menuitem')).to_have_count(5)
 expect(menu.get_by_role('menuitem',name='메타데이터 열기')).to_be_focused();page.keyboard.press('ArrowDown');expect(menu.get_by_role('menuitem',name='좋아요',exact=True)).to_be_focused();page.keyboard.press('Enter');expect(menu).not_to_be_visible()
 page.get_by_role('button',name='좋아요',exact=True).click();expect(page.locator('tbody tr')).to_have_count(1);expect(page.locator('tbody tr')).to_contain_text('Track 0')
 page.get_by_role('button',name='최근',exact=True).click();expect(page.locator('tbody tr')).to_have_count(0)
 page.evaluate("window.__played=['file2'];window.__dispatch('hutch-flags-changed',{kind:'play',id:'file2'})");expect(page.locator('tbody tr')).to_have_count(1);expect(page.locator('tbody tr')).to_contain_text('Track 2')
 page.get_by_role('button',name='로컬 파일',exact=True).click();expect(page.locator('tbody tr')).to_have_count(100)
 before_queries=page.evaluate("window.__calls.filter(c=>c.cmd==='library_tracks').length");page.evaluate("window.__dispatch('hutch-flags-changed',{kind:'play',id:'file0'})");page.wait_for_timeout(100);assert page.evaluate("window.__calls.filter(c=>c.cmd==='library_tracks').length")==before_queries
 page.locator('tbody tr').nth(1).click(button='right');expect(page.get_by_role('menuitem',name='원본 링크 열기')).to_be_disabled();page.keyboard.press('Escape');expect(menu).not_to_be_visible()
 # 재생바 곡 정보는 편집을 열지 않는다.
 before=page.evaluate("window.__calls.filter(c=>c.cmd==='open_track_editor').length");page.locator('.track-info').click();assert page.evaluate("window.__calls.filter(c=>c.cmd==='open_track_editor').length")==before
 page.get_by_role('button',name='재생 대기열',exact=True).click();head=page.locator('.queue header');y=head.bounding_box()['y'];expect(page.locator('.queue img').first).to_be_visible();overlay=page.locator('.playing-overlay');expect(overlay).to_be_visible();assert overlay.bounding_box()['width']==32;assert overlay.locator('.playing-mark').evaluate('(e)=>getComputedStyle(e).color')=='rgb(255, 255, 255)';assert page.locator('.queue img').first.evaluate('(e)=>getComputedStyle(e).opacity')=='1';assert overlay.evaluate('(e)=>getComputedStyle(e).opacity')=='1'
 page.locator('.queue-scroll').evaluate('(e)=>e.scrollTop=2400');page.wait_for_timeout(250);assert head.bounding_box()['y']==y
 assert page.locator('.queue-scroll').evaluate('(e)=>getComputedStyle(e).scrollbarWidth')=='thin';assert page.locator('.queue-scroll button').count()<=12;assert page.locator('.queue-scroll button').first.bounding_box()['height']==40
 covers=page.evaluate("window.__calls.filter(c=>c.cmd==='player_cover').length");assert covers<40,covers
 page.screenshot(path=str(OUT/'queue.png'));page.get_by_role('button',name='대기열 맨 위로').click();assert page.locator('.queue-scroll').evaluate('(e)=>e.scrollTop')==0;page.get_by_role('button',name='재생 대기열',exact=True).click();before_covers=page.evaluate("window.__calls.filter(c=>c.cmd==='player_cover').length");page.get_by_role('button',name='재생 대기열',exact=True).click();expect(page.locator('.queue img').first).to_be_visible();assert page.evaluate("window.__calls.filter(c=>c.cmd==='player_cover').length")==before_covers;page.get_by_role('button',name='재생 대기열',exact=True).click()
 # 강조색 다섯 개, 상태 색 고정, 새 창과 저장값 공유.
 page.get_by_role('button',name='환경설정',exact=True).click();page.get_by_role('button',name='모양',exact=True).click();expect(page.locator('.accents button')).to_have_count(5)
 expected=['rgb(166, 106, 22)','rgb(184, 92, 36)','rgb(35, 122, 120)','rgb(82, 111, 163)','rgb(121, 91, 158)']
 for i,color in enumerate(expected):
  page.locator('.accents button').nth(i).click();assert page.evaluate("getComputedStyle(document.querySelector('.selected')).color")==color
  assert page.evaluate("getComputedStyle(document.documentElement).getPropertyValue('--color-danger').trim()")=='#cf222e'
 page.locator('.accents button').nth(2).click();editor=ctx.new_page();editor.goto('https://hutch.test/');expect(editor.locator('html')).to_have_attribute('data-accent','teal');page.locator('.accents button').nth(4).click();expect(editor.locator('html')).to_have_attribute('data-accent','violet');editor.close()
 page.screenshot(path=str(OUT/'themes.png'));page.reload();expect(page.locator('html')).to_have_attribute('data-accent','violet')
 assert not any(c['cmd'].startswith('youtube_')for c in page.evaluate('window.__calls'))
 assert not errors,errors
 print('PASS: 로컬 NAV·최근/좋아요·우클릭 메뉴·하단 옵션·단일 포커스 테두리·큐 고정 헤더/커버/가상 목록·테마 저장/창 공유')
 b.close()
