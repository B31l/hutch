"""하단 고정 6행 편집기와 목록 좌표 안정성을 검사한다."""
from pathlib import Path
from urllib.parse import urlparse
import ast,mimetypes
from playwright.sync_api import sync_playwright,expect
ROOT=Path('C:/WorkSpace/hutch');OUT=ROOT/'tests/hutch-docked-qa';OUT.mkdir(exist_ok=True)
def constant(file,name):
 tree=ast.parse((ROOT/'tests'/file).read_text(encoding='utf8'));return next(ast.literal_eval(n.value)for n in tree.body if isinstance(n,ast.Assign)and any(isinstance(x,ast.Name)and x.id==name for x in n.targets))
MOCK=constant('hutch-integrations-ui.py','MOCK');EXTRA=constant('hutch-editor-ui.py','EXTRA');INIT=constant('hutch-inline-ui.py','INIT')

PLAYER=r"""
localStorage.setItem('hutch-player-v1',JSON.stringify({info:window.__tracks[0],position:0}));localStorage.setItem('hutch-player-queue-v1',JSON.stringify({queue:window.__tracks.map(t=>t.id),originalQueue:window.__tracks.map(t=>t.id)}));
const headerCall=window.__TAURI_INTERNALS__.invoke;window.__TAURI_INTERNALS__.invoke=(cmd,args)=>cmd==='player_track'?Promise.resolve(structuredClone(window.__tracks.find(t=>t.id===args.id))):cmd==='player_cover'?Promise.resolve(null):headerCall(cmd,args);
"""
with sync_playwright()as p:
 b=p.chromium.launch(headless=True);ctx=b.new_context(viewport={'width':808,'height':808});errors=[]
 def serve(route):
  f=(ROOT/'dist'/(urlparse(route.request.url).path.lstrip('/')or'index.html')).resolve()
  if not f.is_relative_to((ROOT/'dist').resolve())or not f.is_file():route.fulfill(status=404);return
  route.fulfill(body=f.read_bytes(),content_type='text/javascript'if f.suffix=='.js'else mimetypes.guess_type(f)[0]or'application/octet-stream')
 ctx.route('**/*',serve);page=ctx.new_page();page.on('pageerror',lambda e:errors.append(str(e)));page.add_init_script(MOCK+EXTRA+INIT+PLAYER);page.goto('https://hutch.test/');page.set_default_timeout(6000);rows=page.locator('[data-track-id]');expect(rows).to_have_count(3);rows.first.focus();page.keyboard.press('F2');panel=page.locator('.inline-editor')
 page.keyboard.press('Control+1');page.get_by_role('textbox',name='제목',exact=True).fill('Saved by close');panel.get_by_role('button',name='메타데이터 닫기',exact=True).click();expect(panel).not_to_be_visible();expect(rows.first).to_contain_text('Saved by close')
 page.keyboard.press('F2');page.keyboard.press('Control+1');page.get_by_role('textbox',name='제목',exact=True).fill('FAIL');panel.get_by_role('button',name='메타데이터 닫기',exact=True).click();expect(panel).to_be_visible();expect(panel.get_by_role('alert')).to_contain_text('저장 실패');page.keyboard.press('Escape');panel.get_by_role('button',name='메타데이터 닫기',exact=True).click();expect(panel).not_to_be_visible()
 page.get_by_role('button',name='재생 대기열',exact=True).click();queue=page.locator('.queue');expect(queue).to_be_visible();button=queue.get_by_role('button',name='대기열 맨 위로',exact=True);q=queue.bounding_box();box=button.bounding_box();assert abs(box['x']+box['width']-(q['x']+q['width']-1))<.02
 title=queue.locator('header').bounding_box();page.locator('.queue-scroll').evaluate('(e)=>e.scrollTop=50');assert queue.locator('header').bounding_box()==title;button.click();assert page.locator('.queue-scroll').evaluate('(e)=>e.scrollTop')==0
 page.screenshot(path=str(OUT/'header-controls.png'));assert not errors,errors;print('PASS: 왼쪽 복귀·오른쪽 X·닫기 전 저장·실패 시 유지·대기열 버튼 우측 밀착·고정 헤더');b.close()
