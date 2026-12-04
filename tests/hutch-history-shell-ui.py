"""하단 고정 6행 편집기와 목록 좌표 안정성을 검사한다."""
from pathlib import Path
from urllib.parse import urlparse
import ast,mimetypes
from playwright.sync_api import sync_playwright,expect
ROOT=Path('C:/WorkSpace/hutch');OUT=ROOT/'tests/hutch-docked-qa';OUT.mkdir(exist_ok=True)
def constant(file,name):
 tree=ast.parse((ROOT/'tests'/file).read_text(encoding='utf8'));return next(ast.literal_eval(n.value)for n in tree.body if isinstance(n,ast.Assign)and any(isinstance(x,ast.Name)and x.id==name for x in n.targets))
MOCK=constant('hutch-integrations-ui.py','MOCK');EXTRA=constant('hutch-editor-ui.py','EXTRA');INIT=constant('hutch-inline-ui.py','INIT')

HISTORY=r"""
const historyCall=window.__TAURI_INTERNALS__.invoke;
window.__TAURI_INTERNALS__.invoke=async(cmd,args={})=>{
 if(cmd==='history_commits')return [{commitId:'batch',created:Date.now(),direction:'다중 편집 → FS',tracks:3,changes:6,pending:0}];
 if(cmd==='history_changes')return [{id:'change',trackId:'file0',fileName:'Example.mp3',before:{artist:'Old artist'},after:{artist:'New artist'},state:'완료',error:''}];
 if(cmd==='history_conflicts')return [{id:'file0',fileName:'Conflict.mp3',base:{title:'Original'},db:{title:'Edited in HUTCH'},file:{title:'Edited in Explorer'}}];
 return historyCall(cmd,args);
};
"""
with sync_playwright()as p:
 b=p.chromium.launch(headless=True);ctx=b.new_context(viewport={'width':808,'height':808});errors=[]
 def serve(route):
  f=(ROOT/'dist'/(urlparse(route.request.url).path.lstrip('/')or'index.html')).resolve()
  if not f.is_relative_to((ROOT/'dist').resolve())or not f.is_file():route.fulfill(status=404);return
  route.fulfill(body=f.read_bytes(),content_type='text/javascript'if f.suffix=='.js'else mimetypes.guess_type(f)[0]or'application/octet-stream')
 ctx.route('**/*',serve);page=ctx.new_page();page.on('pageerror',lambda e:errors.append(str(e)));page.add_init_script(MOCK+EXTRA+INIT+HISTORY);page.goto('https://hutch.test/');page.set_default_timeout(5000);rows=page.locator('[data-track-id]');expect(rows).to_have_count(3);rows.first.focus();page.keyboard.press('F2');expect(page.locator('.inline-editor nav button')).to_have_count(2);expect(page.locator('.inline-editor').get_by_role('button',name='이력',exact=True)).to_have_count(0)
 page.get_by_role('navigation',name='주 탐색').get_by_role('button',name='이력',exact=True).click();view=page.get_by_role('region',name='편집 이력');expect(view).to_be_visible();expect(view.locator('aside').first).to_contain_text('3곡');expect(view.locator('main')).to_contain_text('Old artist');expect(view.locator('main')).to_contain_text('New artist');expect(view.get_by_role('button',name='작업 복구',exact=True)).to_be_enabled();assert page.locator('.player-bar').is_visible();assert page.locator('.status').inner_text().startswith('이력');assert page.evaluate('document.documentElement.scrollWidth<=innerWidth');page.screenshot(path=str(OUT/'history-shell.png'))
 view.get_by_role('button',name='미해결 충돌',exact=True).click();expect(view.locator('aside').first).to_contain_text('Conflict.mp3');expect(view.locator('main')).to_contain_text('Original');expect(view.locator('main')).to_contain_text('Edited in HUTCH');expect(view.locator('main')).to_contain_text('Edited in Explorer');expect(view.get_by_role('button',name='파일값 전체 선택')).to_be_enabled();expect(view.get_by_role('button',name='적용 검토')).to_be_enabled();page.screenshot(path=str(OUT/'conflict-shell.png'))
 page.get_by_role('navigation',name='주 탐색').get_by_role('button',name='로컬 파일',exact=True).click();expect(rows).to_have_count(3);assert not errors,errors;print('PASS: 다운로드 옆 이력 탭·곡별 이력 탭 제거·커밋별 변경 비교·충돌 3열·복구/충돌 검토 진입 가능·목록 복귀');b.close()
