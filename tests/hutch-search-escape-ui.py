"""하단 고정 6행 편집기와 목록 좌표 안정성을 검사한다."""
from pathlib import Path
from urllib.parse import urlparse
import ast,mimetypes
from playwright.sync_api import sync_playwright,expect
ROOT=Path('C:/WorkSpace/hutch');OUT=ROOT/'tests/hutch-docked-qa';OUT.mkdir(exist_ok=True)
def constant(file,name):
 tree=ast.parse((ROOT/'tests'/file).read_text(encoding='utf8'));return next(ast.literal_eval(n.value)for n in tree.body if isinstance(n,ast.Assign)and any(isinstance(x,ast.Name)and x.id==name for x in n.targets))
MOCK=constant('hutch-integrations-ui.py','MOCK');EXTRA=constant('hutch-editor-ui.py','EXTRA');INIT=constant('hutch-inline-ui.py','INIT')

BULK=constant('hutch-selection-ui.py','BULK')
with sync_playwright()as p:
 b=p.chromium.launch(headless=True);ctx=b.new_context(viewport={'width':808,'height':808});errors=[]
 def serve(route):
  f=(ROOT/'dist'/(urlparse(route.request.url).path.lstrip('/')or'index.html')).resolve()
  if not f.is_relative_to((ROOT/'dist').resolve())or not f.is_file():route.fulfill(status=404);return
  route.fulfill(body=f.read_bytes(),content_type='text/javascript'if f.suffix=='.js'else mimetypes.guess_type(f)[0]or'application/octet-stream')
 ctx.route('**/*',serve);page=ctx.new_page();page.on('pageerror',lambda e:errors.append(str(e)));page.add_init_script(MOCK+EXTRA+INIT+BULK);page.goto('https://hutch.test/');page.set_default_timeout(6000);rows=page.locator('[data-track-id]');expect(rows).to_have_count(200);search=page.get_by_role('textbox',name='검색 또는 URL 입력',exact=True);panel=page.locator('.inline-editor')
 rows.first.click();rows.first.focus();page.keyboard.press('Control+f');expect(search).to_be_focused();page.keyboard.press('Escape');expect(rows.first).to_be_focused();expect(panel).not_to_be_visible()
 page.keyboard.press('F2');expect(panel).to_be_focused();page.keyboard.press('Control+f');search.fill('0999');page.keyboard.press('Escape');expect(panel).to_be_visible();expect(panel).to_be_focused();expect(search).to_have_value('0999');page.keyboard.press('Escape');expect(panel).not_to_be_visible()
 page.keyboard.press('Control+f');search.fill('');page.keyboard.press('Escape');expect(rows).to_have_count(200);rows.first.focus();page.keyboard.press('F2');page.keyboard.press('Control+1');page.get_by_role('textbox',name='제목',exact=True).fill('Saved before search');page.keyboard.press('Control+f');expect(search).to_be_focused();page.keyboard.press('Escape');expect(panel).to_be_focused();expect(panel).to_be_visible();assert any(c['cmd']=='editor_save'and c['args']['edit']['value']=='Saved before search'for c in page.evaluate('window.__calls'))
 # 다중 편집의 미적용 초안도 검색 Esc로 사라지지 않는다.
 page.keyboard.press('F2');rows.first.click();rows.nth(1).click(modifiers=['Control']);rows.first.click(button='right');page.get_by_role('menuitem').first.click();panel.locator('.field').filter(has=page.locator('span',has_text='설명')).locator('.value').click();page.get_by_role('textbox',name='설명',exact=True).fill('Pending bulk');page.keyboard.press('Control+f');expect(search).to_be_focused();page.keyboard.press('Escape');expect(panel).to_be_visible();expect(panel).to_contain_text('Pending bulk');expect(panel.get_by_role('button',name='적용',exact=True)).to_be_enabled();assert not any(c['cmd']=='editor_bulk_apply'for c in page.evaluate('window.__calls'))
 assert not errors,errors;print('PASS: 검색 Esc만 종료·이전 포커스 복귀·검색어 유지·단일 저장 후 복귀·다중 미적용 초안 유지');b.close()
