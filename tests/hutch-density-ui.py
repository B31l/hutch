"""목록 보기·밀도 저장·키보드·스크롤 이격을 검사한다."""
from pathlib import Path
from urllib.parse import urlparse
import ast,mimetypes
from playwright.sync_api import sync_playwright,expect
ROOT=Path(__file__).resolve().parents[1];OUT=Path(__file__).parent/'hutch-density-qa';OUT.mkdir(exist_ok=True)
tree=ast.parse((ROOT/'tests/hutch-integrations-ui.py').read_text(encoding='utf8'));MOCK=next(ast.literal_eval(n.value)for n in tree.body if isinstance(n,ast.Assign)and any(isinstance(x,ast.Name)and x.id=='MOCK'for x in n.targets))
with sync_playwright()as p:
 b=p.chromium.launch(headless=True);ctx=b.new_context(viewport={'width':808,'height':808});errors=[]
 def serve(route):
  f=(ROOT/'dist'/(urlparse(route.request.url).path.lstrip('/')or'index.html')).resolve()
  if not f.is_relative_to((ROOT/'dist').resolve())or not f.is_file():route.fulfill(status=404);return
  route.fulfill(body=f.read_bytes(),content_type='text/javascript'if f.suffix=='.js'else mimetypes.guess_type(f)[0]or'application/octet-stream')
 ctx.route('**/*',serve);page=ctx.new_page();page.on('pageerror',lambda e:errors.append(str(e)));page.add_init_script(MOCK+"window.__status.root='C:/QA';window.__tracks=Array.from({length:200},(_,i)=>({...window.__tracks[0],id:'file'+i,fileName:'Artist - Track '+i+'.mp3'}));");page.goto('https://hutch.test/');expect(page.locator('tbody tr')).to_have_count(200)
 assert page.locator('tbody tr').first.bounding_box()['height']==24;expect(page.locator('thead th')).to_have_count(5);row=page.locator('tbody tr').first;row.focus();expect(row.locator('.row-marker')).to_have_text('>');page.keyboard.press('Alt+1');expect(page.locator('thead th')).to_have_count(2);expect(page.locator('tbody tr').first.locator('td')).to_have_count(2)
 page.keyboard.press('Alt+2');expect(page.locator('thead th')).to_have_count(5);page.keyboard.press('PageDown');assert page.locator('tbody tr[aria-selected="true"]').count()==1;assert page.locator('tbody tr[aria-selected="true"]').evaluate('(e)=>e.rowIndex')>2
 page.get_by_role('button',name='기본 행 간격',exact=True).click();assert page.locator('tbody tr').first.bounding_box()['height']==28;page.get_by_role('button',name='간단히 보기',exact=True).click();page.reload();expect(page.get_by_role('button',name='간단히 보기',exact=True)).to_have_attribute('aria-pressed','true');expect(page.get_by_role('button',name='기본 행 간격',exact=True)).to_have_attribute('aria-pressed','true');expect(page.locator('thead th')).to_have_count(2)
 page.get_by_role('button',name='자세히 보기',exact=True).click();page.get_by_role('button',name='촘촘한 행 간격',exact=True).click();rail=page.get_by_role('scrollbar');expect(rail).to_be_visible();box=rail.bounding_box();assert 808-box['x']-box['width']==8;page.mouse.move(400,20);page.screenshot(path=str(OUT/'dense.png'));assert page.evaluate('document.documentElement.scrollWidth<=innerWidth');assert not errors,errors;print('PASS: 24/28px 행·간단히/자세히·설정 저장·Alt+1/2·PageDown·선택 표시·스크롤바 8px 이격');b.close()
