"""하단 고정 6행 편집기와 목록 좌표 안정성을 검사한다."""
from pathlib import Path
from urllib.parse import urlparse
import ast,mimetypes
from playwright.sync_api import sync_playwright,expect
ROOT=Path('C:/WorkSpace/hutch');OUT=ROOT/'tests/hutch-docked-qa';OUT.mkdir(exist_ok=True)
def constant(file,name):
 tree=ast.parse((ROOT/'tests'/file).read_text(encoding='utf8'));return next(ast.literal_eval(n.value)for n in tree.body if isinstance(n,ast.Assign)and any(isinstance(x,ast.Name)and x.id==name for x in n.targets))
MOCK=constant('hutch-integrations-ui.py','MOCK');EXTRA=constant('hutch-editor-ui.py','EXTRA');INIT=constant('hutch-inline-ui.py','INIT')

MORE=r"""
window.__tracks=Array.from({length:100},(_,i)=>({...structuredClone(window.__tracks[0]),id:'file'+i,fileName:'Track '+i+'.mp3',metadata:{...window.__tracks[0].metadata,title:'Track '+i}}));window.__status.total=100;
const navCall=window.__TAURI_INTERNALS__.invoke;
window.__TAURI_INTERNALS__.invoke=async(cmd,args={})=>{if(cmd==='library_tracks')return structuredClone(window.__tracks.slice(args.offset||0,(args.offset||0)+201));if(cmd==='player_queue')return window.__tracks.map(t=>t.id);return navCall(cmd,args);};
localStorage.setItem('hutch-player-v1',JSON.stringify({info:window.__tracks[5],position:0,volume:.5,repeat:'all',shuffle:false}));
"""
with sync_playwright()as p:
 b=p.chromium.launch(headless=True);ctx=b.new_context(viewport={'width':808,'height':808});errors=[]
 def serve(route):
  f=(ROOT/'dist'/(urlparse(route.request.url).path.lstrip('/')or'index.html')).resolve()
  if not f.is_relative_to((ROOT/'dist').resolve())or not f.is_file():route.fulfill(status=404);return
  route.fulfill(body=f.read_bytes(),content_type='text/javascript'if f.suffix=='.js'else mimetypes.guess_type(f)[0]or'application/octet-stream')
 ctx.route('**/*',serve);page=ctx.new_page();page.on('pageerror',lambda e:errors.append(str(e)));page.add_init_script(MOCK+EXTRA+INIT+MORE);page.goto('https://hutch.test/');page.set_default_timeout(5000)
 rows=page.locator('tr[data-track-id]');expect(rows).to_have_count(100);rows.nth(40).focus();page.keyboard.press('F2');panel=page.locator('.inline-editor');expect(panel).to_be_focused()
 page.keyboard.press('Control+1');names=['제목','아티스트','원본 링크','설명','앨범','앨범 아티스트','연도','트랙 번호']
 for name in names[1:]+names[:1]:
  page.keyboard.press('ArrowDown');expect(page.get_by_role('textbox',name=name,exact=True)).to_be_focused()
 page.keyboard.press('ArrowUp');expect(page.get_by_role('textbox',name='트랙 번호',exact=True)).to_be_focused();page.keyboard.press('Escape');expect(panel).to_be_visible()
 panel.locator('.filename-value').dblclick();filename=page.get_by_role('textbox',name='파일명',exact=True);expect(filename).to_be_focused();expect(filename).to_have_value('Track 40');page.keyboard.press('Escape')
 page.keyboard.press('Control+2');artist=page.get_by_role('textbox',name='아티스트',exact=True);artist.fill('Artist');artist.dispatch_event('input');expect(page.locator('.suggestions')).to_be_visible();page.keyboard.press('ArrowDown');expect(artist).to_be_focused();page.keyboard.press('Escape')
 page.keyboard.press('Control+4');description=page.get_by_role('textbox',name='설명',exact=True);description.fill('saved before reveal');page.evaluate("document.querySelector('.table-scroll').scrollTop=0")
 panel.get_by_role('button',name='편집 중인 곡으로 이동',exact=True).click();expect(description).to_be_focused();expect(description).to_have_value('saved before reveal')
 delta=page.evaluate("()=>{const v=document.querySelector('.table-scroll'),r=document.querySelector('[data-track-id=\"file40\"]'),h=document.querySelector('th').getBoundingClientRect().height;return r.getBoundingClientRect().y+r.clientHeight/2-(v.getBoundingClientRect().y+h+(v.clientHeight-h)/2)}")
 assert abs(delta)<2,delta
 page.keyboard.press('Escape');page.keyboard.press('Escape');expect(panel).not_to_be_visible()
 page.locator('.track-info').dblclick();expect(page.locator('[data-track-id="file5"]')).to_have_attribute('aria-selected','true');expect(panel).not_to_be_visible()
 page.keyboard.press('F2');expect(panel).to_be_visible();rows.nth(8).click();page.locator('.track-info').dblclick();expect(panel.locator('.editing-file')).to_contain_text('Track 5.mp3');expect(page.locator('[data-track-id="file5"]')).to_have_attribute('aria-selected','true')
 assert not errors,errors;print('PASS: 8항목 방향키 순환·자동완성 우선·파일명 더블클릭·저장 후 중앙복귀/입력포커스 복원·재생바 보기/편집 모드 유지');b.close()
