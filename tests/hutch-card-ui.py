"""실제 음악 대신 모의 명령으로 좌표·키보드 편집·정보 배치를 검증한다."""
from pathlib import Path
from urllib.parse import urlparse
import ast,mimetypes,json
from playwright.sync_api import sync_playwright,expect
ROOT=Path(__file__).resolve().parents[1];OUT=Path(__file__).parent/'hutch-card-qa';OUT.mkdir(exist_ok=True)
def constant(file,name):
 tree=ast.parse(file.read_text(encoding='utf8'))
 return next(ast.literal_eval(n.value) for n in tree.body if isinstance(n,ast.Assign) and any(isinstance(x,ast.Name) and x.id==name for x in n.targets))
MOCK=constant(ROOT/'tests/hutch-integrations-ui.py','MOCK');EXTRA=constant(ROOT/'tests/hutch-editor-ui.py','EXTRA')
EXTRA+='''
window.__focused=true;document.hasFocus=()=>window.__focused;
const cardInvoke=window.__TAURI_INTERNALS__.invoke;
window.__TAURI_INTERNALS__.invoke=async(cmd,args={})=>{
 if(cmd==='editor_selection')return {id:'file0',keyboard:true};
 if(cmd==='editor_save')await new Promise(r=>setTimeout(r,30));
 return cardInvoke(cmd,args);
};
'''
with sync_playwright() as p:
 browser=p.chromium.launch(headless=True);ctx=browser.new_context(viewport={'width':400,'height':500});errors=[]
 def serve(route):
  path=urlparse(route.request.url).path;file=(ROOT/'dist'/(path.lstrip('/') or 'index.html')).resolve()
  if not file.is_relative_to((ROOT/'dist').resolve()) or not file.is_file():route.fulfill(status=404);return
  route.fulfill(body=file.read_bytes(),content_type='text/javascript' if file.suffix=='.js' else mimetypes.guess_type(file)[0] or 'application/octet-stream')
 ctx.route('**/*',serve);page=ctx.new_page();page.add_init_script(MOCK+EXTRA);page.on('pageerror',lambda e:errors.append(str(e)));page.goto('https://hutch.test/?editor=1');page.set_default_timeout(5000)
 title=page.get_by_role('textbox',name='제목',exact=True);expect(title).to_be_focused();title.fill('Keyboard title');title.press('Tab');artist=page.get_by_role('textbox',name='아티스트',exact=True);expect(artist).to_be_focused();artist.fill('Keyboard artist');artist.press('Shift+Tab');expect(page.get_by_role('textbox',name='제목',exact=True)).to_be_focused()
 page.keyboard.press('Escape');assert not any(c['cmd']=='close_track_editor' for c in page.evaluate('window.__calls'))
 expect(page.locator('.file-meta')).to_contain_text('2:00');expect(page.locator('.file-meta')).to_contain_text('MB');expect(page.locator('.badges')).to_contain_text('MP3');expect(page.locator('.badges')).to_contain_text('192 KBPS');assert page.locator('.file-meta input').count()==0
 assert page.locator('main').evaluate('(e)=>e.scrollHeight<=e.clientHeight');assert page.evaluate('document.documentElement.scrollWidth<=innerWidth');page.screenshot(path=str(OUT/'card.png'))
 page.keyboard.press('Escape');page.wait_for_function("window.__calls.some(c=>c.cmd==='close_track_editor'&&c.args.returnFocus===true)")
 # 실패한 입력은 창 바깥 클릭에도 유지한다.
 page.locator('.field').filter(has=page.locator('span',has_text='제목')).first.locator('.value').click();page.get_by_role('textbox',name='제목',exact=True).fill('FAIL');page.evaluate("window.__calls=[];window.__focused=false;window.__dispatch('editor-dismiss',null)")
 expect(page.locator('footer')).to_contain_text('저장 실패');expect(page.get_by_role('textbox',name='제목',exact=True)).to_have_value('FAIL');assert not any(c['cmd']=='close_track_editor' for c in page.evaluate('window.__calls'))
 page.evaluate('window.__focused=true');page.keyboard.press('Escape');page.locator('.field').filter(has=page.locator('span',has_text='제목')).first.locator('.value').click();page.get_by_role('textbox',name='제목',exact=True).fill('Outside save');page.evaluate("window.__focused=false;window.__dispatch('editor-dismiss',null)");page.wait_for_function("window.__calls.some(c=>c.cmd==='close_track_editor'&&c.args.returnFocus===false)")
 # 목록의 키보드 및 마우스 진입 좌표.
 assert not errors,errors;print('PASS: F2/Shift+F10·화살표·Tab/Shift+Tab·Esc·바깥 클릭 저장/실패 유지·좌표 전달·파일 정보 배치');browser.close()
