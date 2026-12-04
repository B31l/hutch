"""저장 게이트와 메뉴·입력·편집 모드의 우선순위 및 커버 배치를 검사한다."""
from pathlib import Path
from urllib.parse import urlparse
import ast,mimetypes
from playwright.sync_api import sync_playwright,expect
ROOT=Path('C:/WorkSpace/hutch');OUT=ROOT/'tests/hutch-editor-flow-qa';OUT.mkdir(exist_ok=True)
def constant(file,name):
 tree=ast.parse((ROOT/'tests'/file).read_text(encoding='utf8'));return next(ast.literal_eval(n.value)for n in tree.body if isinstance(n,ast.Assign)and any(isinstance(x,ast.Name)and x.id==name for x in n.targets))
MOCK=constant('hutch-integrations-ui.py','MOCK');EXTRA=constant('hutch-editor-ui.py','EXTRA');INIT=constant('hutch-inline-ui.py','INIT')
with sync_playwright()as p:
 b=p.chromium.launch(headless=True);ctx=b.new_context(viewport={'width':808,'height':808});errors=[]
 def serve(route):
  f=(ROOT/'dist'/(urlparse(route.request.url).path.lstrip('/')or'index.html')).resolve()
  if not f.is_relative_to((ROOT/'dist').resolve())or not f.is_file():route.fulfill(status=404);return
  route.fulfill(body=f.read_bytes(),content_type='text/javascript'if f.suffix=='.js'else mimetypes.guess_type(f)[0]or'application/octet-stream')
 ctx.route('**/*',serve);page=ctx.new_page();page.on('pageerror',lambda e:errors.append(str(e)));page.add_init_script(MOCK+EXTRA+INIT);page.goto('https://hutch.test/');page.set_default_timeout(6000)
 rows=page.locator('tr[data-track-id]');expect(rows).to_have_count(3);rows.first.focus();page.keyboard.press('F2');panel=page.locator('.inline-editor');expect(panel).to_be_focused()
 # 입력 Esc는 취소만. 두 번째 Esc는 편집 종료.
 page.keyboard.press('Control+1');page.get_by_role('textbox',name='제목',exact=True).fill('Discard me');page.keyboard.press('Escape');expect(panel).to_be_focused();expect(panel.locator('.fields .value').first).to_have_text('Track 0');assert not any(c['cmd']=='editor_save'for c in page.evaluate('window.__calls'));page.keyboard.press('Escape');expect(panel).not_to_be_visible()
 rows.first.focus();page.keyboard.press('F2');page.keyboard.press('Control+8');page.keyboard.press('Tab');expect(page.get_by_role('textbox',name='제목',exact=True)).to_be_focused();page.keyboard.press('Shift+Tab');expect(page.get_by_role('textbox',name='트랙 번호',exact=True)).to_be_focused();page.keyboard.press('Escape')
 # 파일명은 마우스로 열리지 않고 Ctrl+Backquote로만 입력한다.
 rows.first.click();expect(panel.locator('input')).to_have_count(0);page.keyboard.press('Control+Backquote');expect(page.get_by_role('textbox',name='파일명',exact=True)).to_be_focused();page.keyboard.press('Escape')
 # 메뉴가 최상위: 방향키는 곡 전환이 아니라 메뉴 이동, Esc 한 번은 메뉴만 닫음.
 rows.first.click(button='right');menu=page.get_by_role('menu',name='곡 기능');expect(menu.get_by_role('menuitem',name='메타데이터 닫기')).to_be_visible();page.keyboard.press('ArrowDown');expect(menu.get_by_role('menuitem',name='좋아요',exact=True)).to_be_focused();assert page.evaluate('window.__detail.track.id')=='file0';page.keyboard.press('Escape');expect(menu).not_to_be_visible();expect(panel).to_be_visible();page.keyboard.press('Escape');expect(panel).not_to_be_visible()
 # 저장을 지연시켜 탭 이동이 먼저 발생하지 않는지 검사한다.
 rows.first.focus();page.keyboard.press('F2');page.keyboard.press('Control+2');page.get_by_role('textbox',name='아티스트',exact=True).fill('Save before settings')
 page.evaluate("()=>{const invoke=window.__TAURI_INTERNALS__.invoke;window.__TAURI_INTERNALS__.invoke=async(cmd,args)=>{if(cmd==='editor_save')await new Promise(r=>setTimeout(r,250));return invoke(cmd,args)}}")
 page.get_by_role('button',name='환경설정',exact=True).click();expect(panel).to_be_visible();expect(page.get_by_role('heading',name='로컬 파일 연동')).to_be_visible();assert page.evaluate("window.__detail.track.metadata.artist")=='Save before settings'
 page.get_by_role('navigation',name='주 탐색').get_by_role('button',name='로컬 파일',exact=True).click();expect(rows).to_have_count(3);rows.first.focus();page.keyboard.press('F2');page.keyboard.press('Control+1');page.get_by_role('textbox',name='제목',exact=True).fill('FAIL');page.get_by_role('button',name='환경설정',exact=True).click();expect(panel.get_by_role('alert')).to_contain_text('저장 실패');expect(page.get_by_role('heading',name='로컬 파일 연동')).to_have_count(0)
 # 실패한 저장 뒤 재생 요청은 입력을 원래대로 되돌리고 진행한다.
 page.evaluate("()=>{window.__plays=0;const call=window.__TAURI_INTERNALS__.invoke;window.__TAURI_INTERNALS__.invoke=async(cmd,args)=>{if(cmd==='player_queue'){window.__plays++;return window.__tracks.map(t=>t.id);}return call(cmd,args)}}")
 rows.nth(1).dblclick();page.wait_for_function('window.__plays===1');assert page.evaluate("window.__detail.track.metadata.title")!='FAIL';expect(panel).to_be_visible()
 # 커버 크기는 footer 좌측에 항상 표시. hover 도구는 2×2, NAV와 커버 사이 왼쪽 패딩 없음.
 page.keyboard.press('F2');expect(panel).not_to_be_visible();page.evaluate("window.__cover='data:image/svg+xml,'+encodeURIComponent('<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"80\" height=\"80\"><rect width=\"80\" height=\"80\" fill=\"gray\"/></svg>')");rows.first.focus();page.keyboard.press('F2');expect(panel.locator('.image img')).to_be_visible();expect(panel.locator('footer .cover-size')).to_have_text('80 × 80');assert panel.locator('.image-size').count()==0
 nav=panel.locator('nav').bounding_box();cover=panel.locator('.cover').bounding_box();assert nav['x']+nav['width']==cover['x'];panel.locator('.cover').hover();buttons=panel.locator('.cover-actions button').evaluate_all('els=>els.map(e=>e.getBoundingClientRect().toJSON())');assert len(buttons)==3 and len(set(v['y']for v in buttons))==1;page.screenshot(path=str(OUT/'flow.png'))
 page.keyboard.press('F2');expect(panel).not_to_be_visible();page.evaluate("window.__tracks=Array.from({length:201},(_,i)=>({...window.__tracks[0],id:'file'+i,fileName:'Track '+i+'.mp3',metadata:{...window.__tracks[0].metadata,title:'Track '+i}}));window.__dispatch('hutch-library-changed',{...window.__status,total:201,changed:1,phase:'idle'})");expect(rows).to_have_count(200);rows.last.focus();page.keyboard.press('F2');page.keyboard.press('ArrowDown');page.wait_for_function("window.__detail.track.id==='file200'");page.keyboard.press('ArrowUp');page.wait_for_function("window.__detail.track.id==='file199'")
 assert not errors,errors;print('PASS: 저장 후 동작/실패 차단·입력 Esc 취소·메뉴 우선권·Tab 순환·Ctrl` 파일명·실패 후 입력 복원/재생·커버 footer/2×2')
 b.close()
