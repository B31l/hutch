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
 ctx.route('**/*',serve);page=ctx.new_page();page.on('pageerror',lambda e:errors.append(str(e)));page.add_init_script(MOCK+EXTRA+INIT+BULK+"localStorage.setItem('hutch-file-density','normal');");page.goto('https://hutch.test/');page.set_default_timeout(6000);rows=page.locator('[data-track-id]');expect(rows).to_have_count(200)
 expect(page.locator('.view-options button')).to_have_count(2);assert rows.first.bounding_box()['height']==24
 artist=page.get_by_role('button',name='아티스트 오름차순',exact=True);artist.click();expect(artist).to_have_class('sort-heading active');assert '↑'not in page.locator('thead').inner_text()and'↓'not in page.locator('thead').inner_text()
 assert artist.evaluate('(e)=>getComputedStyle(e).color')!=page.get_by_role('button',name='파일명 오름차순',exact=True).evaluate('(e)=>getComputedStyle(e).color')
 page.get_by_role('button',name='간단히 보기',exact=True).click();expect(page.locator('thead th')).to_have_count(2);expect(page.get_by_role('button',name='파일명 오름차순',exact=True)).to_have_class('sort-heading active');assert page.evaluate("localStorage.getItem('hutch-list-sort')")=='fileName'
 page.get_by_role('button',name='자세히 보기',exact=True).click();expect(page.locator('thead th')).to_have_count(5);expect(page.get_by_role('button',name='파일명 오름차순',exact=True)).to_have_class('sort-heading active');expect(page.get_by_role('button',name='아티스트 오름차순',exact=True)).not_to_have_class('sort-heading active')
 rows.first.click();rows.first.focus();rail=page.get_by_role('scrollbar',name='로컬 파일 목록 위치',exact=True);rail.click();expect(rail).not_to_be_focused();rail.focus();assert rail.evaluate('(e)=>getComputedStyle(e).outlineStyle')=='none';page.keyboard.press('End');assert page.locator('.table-scroll').evaluate('(e)=>e.scrollTop')>0
 page.screenshot(path=str(OUT/'compact-sort.png'));assert not errors,errors;print('PASS: 24px 고정·밀도 버튼 제거·활성 정렬 라벨만 강조·보기 전환 파일명 초기화·마우스 스크롤바 포커스/테두리 제거');b.close()
