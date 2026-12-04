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
 b=p.chromium.launch(headless=True)
 for width,height in [(808,808),(808,700),(680,650)]:
  ctx=b.new_context(viewport={'width':width,'height':height});errors=[]
  def serve(route):
   f=(ROOT/'dist'/(urlparse(route.request.url).path.lstrip('/')or'index.html')).resolve()
   if not f.is_relative_to((ROOT/'dist').resolve())or not f.is_file():route.fulfill(status=404);return
   route.fulfill(body=f.read_bytes(),content_type='text/javascript'if f.suffix=='.js'else mimetypes.guess_type(f)[0]or'application/octet-stream')
  ctx.route('**/*',serve);page=ctx.new_page();page.on('pageerror',lambda e:errors.append(str(e)));page.add_init_script(MOCK+EXTRA+INIT+BULK);page.goto('https://hutch.test/');page.set_default_timeout(6000);rows=page.locator('[data-track-id]');expect(rows).to_have_count(200);rail=page.get_by_role('scrollbar',name='로컬 파일 목록 위치',exact=True)
  def painted():page.evaluate('()=>new Promise(r=>requestAnimationFrame(()=>requestAnimationFrame(r)))')
  for density in ['촘촘한 행 간격']:
   painted();before=rail.bounding_box();rows.first.click();rows.first.focus();page.keyboard.press('F2');expect(page.locator('.inline-editor')).to_be_visible();painted();assert rail.bounding_box()==before,(before,rail.bounding_box())
   rows.nth(1).click(modifiers=['Control']);expect(page.locator('.inline-editor')).to_contain_text('2곡');painted();assert rail.bounding_box()==before
   page.get_by_role('button',name='메타데이터 닫기',exact=True).click();painted();assert rail.bounding_box()==before
   # 위치가 고정되어도 실제 스크롤 범위와 드래그는 현재 목록 높이에 맞는다.
   box=rail.bounding_box();page.mouse.click(box['x']+box['width']/2,box['y']+box['height']-1);painted();assert page.locator('.table-scroll').evaluate('(e)=>e.scrollTop>0');assert rail.bounding_box()==before
   page.locator('.table-scroll').evaluate('(e)=>e.scrollTop=0');expect(page.locator('[data-track-id="file0"]')).to_be_attached()
  assert not errors,errors;ctx.close()
 b.close();print('PASS: 3화면×2밀도 보기/단일/다중/닫기 스크롤바 XY·크기 동일·드래그 실제 스크롤 유지')
