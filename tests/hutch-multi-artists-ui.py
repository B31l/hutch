"""하단 고정 6행 편집기와 목록 좌표 안정성을 검사한다."""
from pathlib import Path
from urllib.parse import urlparse
import ast,mimetypes
from playwright.sync_api import sync_playwright,expect
ROOT=Path('C:/WorkSpace/hutch');OUT=ROOT/'tests/hutch-docked-qa';OUT.mkdir(exist_ok=True)
def constant(file,name):
 tree=ast.parse((ROOT/'tests'/file).read_text(encoding='utf8'));return next(ast.literal_eval(n.value)for n in tree.body if isinstance(n,ast.Assign)and any(isinstance(x,ast.Name)and x.id==name for x in n.targets))
MOCK=constant('hutch-integrations-ui.py','MOCK');EXTRA=constant('hutch-editor-ui.py','EXTRA');INIT=constant('hutch-inline-ui.py','INIT')

SUGGEST=r"""
const multiCall=window.__TAURI_INTERNALS__.invoke;
window.__TAURI_INTERNALS__.invoke=async(cmd,args={})=>{if(cmd==='editor_suggestions'){window.__calls.push({cmd,args});return Array.from({length:8},(_,i)=>[args.query+' '+i,8-i]);}return multiCall(cmd,args);};
"""
with sync_playwright()as p:
 b=p.chromium.launch(headless=True);ctx=b.new_context(viewport={'width':808,'height':808});errors=[]
 def serve(route):
  f=(ROOT/'dist'/(urlparse(route.request.url).path.lstrip('/')or'index.html')).resolve()
  if not f.is_relative_to((ROOT/'dist').resolve())or not f.is_file():route.fulfill(status=404);return
  route.fulfill(body=f.read_bytes(),content_type='text/javascript'if f.suffix=='.js'else mimetypes.guess_type(f)[0]or'application/octet-stream')
 ctx.route('**/*',serve);page=ctx.new_page();page.on('pageerror',lambda e:errors.append(str(e)));page.add_init_script(MOCK+EXTRA+INIT+SUGGEST);page.goto('https://hutch.test/');page.set_default_timeout(5000)
 rows=page.locator('tr[data-track-id]');expect(rows).to_have_count(3);rows.first.focus();page.keyboard.press('F2');page.keyboard.press('Control+2');artist=page.get_by_role('textbox',name='아티스트',exact=True)
 artist.fill('First');page.keyboard.press('End');page.keyboard.type('; Second');options=page.locator('.suggestions');expect(options).to_be_visible();expect(options.locator('button')).to_have_count(8)
 assert page.evaluate("window.__calls.filter(c=>c.cmd==='editor_suggestions').at(-1).args.query")=='Second'
 assert options.bounding_box()['height']==74;assert options.evaluate('(e)=>e.scrollHeight>e.clientHeight')
 page.keyboard.press('ArrowDown');page.keyboard.press('Enter');expect(artist).to_have_value('First; Second 0');page.keyboard.type('; Third');expect(options).to_be_visible();expect(options.locator('button').first).to_contain_text('Third')
 for _ in range(8):page.keyboard.press('ArrowDown')
 assert options.evaluate('(e)=>e.scrollTop')>0
 page.keyboard.press('Enter');expect(artist).to_have_value('First; Second 0; Third 7');page.keyboard.press('Enter');expect(page.locator('.inline-editor')).to_be_focused()
 assert any(c['cmd']=='editor_save'and c['args']['edit']['value']=='First; Second 0; Third 7'for c in page.evaluate('window.__calls'))
 page.get_by_role('button',name='기본 행 간격',exact=True).click();page.keyboard.press('Control+6');album_artist=page.get_by_role('textbox',name='앨범 아티스트',exact=True);album_artist.fill('One; Two');page.keyboard.press('End');album_artist.dispatch_event('input');expect(options).to_be_visible();assert options.bounding_box()['height']==86
 expect(options.locator('button').first).to_contain_text('Two');page.keyboard.press('ArrowDown');page.keyboard.press('Enter');expect(album_artist).to_have_value('One; Two 0')
 assert not errors,errors;print('PASS: 두 번째·세 번째 아티스트 추천·현재 항목만 대체·키보드 후보 스크롤·3행 높이(24/28px)·앨범 아티스트 동일 규칙');b.close()
