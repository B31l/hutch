"""오른쪽 눈금 스크롤바의 위치·드래그·휠·키보드·레이아웃을 검사한다."""
from pathlib import Path
from urllib.parse import urlparse
import ast,mimetypes
from playwright.sync_api import sync_playwright,expect
ROOT=Path(__file__).resolve().parents[1]
tree=ast.parse((ROOT/'tests/hutch-integrations-ui.py').read_text(encoding='utf8'))
MOCK=next(ast.literal_eval(n.value) for n in tree.body if isinstance(n,ast.Assign) and any(isinstance(x,ast.Name) and x.id=='MOCK' for x in n.targets))
with sync_playwright() as p:
 browser=p.chromium.launch(headless=True);context=browser.new_context(viewport={'width':808,'height':808})
 def serve(route):
  f=(ROOT/'dist'/(urlparse(route.request.url).path.lstrip('/')or'index.html')).resolve()
  if not f.is_relative_to((ROOT/'dist').resolve())or not f.is_file():route.fulfill(status=404);return
  route.fulfill(body=f.read_bytes(),content_type='text/javascript'if f.suffix=='.js'else mimetypes.guess_type(f)[0]or'application/octet-stream')
 context.route('**/*',serve);page=context.new_page();errors=[];page.on('pageerror',lambda e:errors.append(str(e)));page.add_init_script(MOCK+"window.__status.root='C:/QA';");page.goto('https://hutch.test/');expect(page.locator('tbody tr')).to_have_count(3);before=page.locator('table').bounding_box();expect(page.get_by_role('scrollbar')).to_have_count(0)
 page.evaluate("window.__tracks=Array.from({length:200},(_,i)=>({...window.__tracks[0],id:'file'+i,metadata:{...window.__tracks[0].metadata,title:'Track '+i}}));window.__dispatch('hutch-library-changed',{...window.__status,changed:1,total:200})");expect(page.locator('tbody tr')).to_have_count(200);rail=page.get_by_role('scrollbar',name='로컬 파일 목록 위치');expect(rail).to_be_visible();box=rail.bounding_box();after=page.locator('table').bounding_box();assert box['x']+box['width']==800 and box['width']==28;assert before['x']==after['x'] and before['width']==after['width']
 calls=len(page.evaluate("window.__calls.filter(c=>c.cmd==='library_tracks')"));page.mouse.move(box['x']+10,box['y']+box['height']/2);expect(page.get_by_role('tooltip')).to_contain_text('Track');preview=page.get_by_role('tooltip').bounding_box();assert preview['x']+preview['width']<box['x']
 page.mouse.wheel(0,300);page.wait_for_function("document.querySelector('.table-scroll').scrollTop>0");rail.focus();page.keyboard.press('End');page.wait_for_function("letE=document.querySelector('.table-scroll');letE.scrollTop===letE.scrollHeight-letE.clientHeight");page.keyboard.press('Home');page.wait_for_function("document.querySelector('.table-scroll').scrollTop===0")
 page.mouse.move(box['x']+12,box['y']+2);page.mouse.down();page.mouse.move(box['x']+12,box['y']+box['height']-1);page.mouse.up();page.wait_for_function("document.querySelector('.table-scroll').scrollTop>4000");assert len(page.evaluate("window.__calls.filter(c=>c.cmd==='library_tracks')"))==calls
 assert not errors,errors;print('PASS: 우측 오버레이·호버 미리보기·휠·드래그·Home/End·레이아웃 유지·스크롤 중 추가 DB 조회 없음');browser.close()
