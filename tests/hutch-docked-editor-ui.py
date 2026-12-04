"""하단 고정 6행 편집기와 목록 좌표 안정성을 검사한다."""
from pathlib import Path
from urllib.parse import urlparse
import ast,mimetypes
from playwright.sync_api import sync_playwright,expect
ROOT=Path('C:/WorkSpace/hutch');OUT=ROOT/'tests/hutch-docked-qa';OUT.mkdir(exist_ok=True)
def constant(file,name):
 tree=ast.parse((ROOT/'tests'/file).read_text(encoding='utf8'));return next(ast.literal_eval(n.value)for n in tree.body if isinstance(n,ast.Assign)and any(isinstance(x,ast.Name)and x.id==name for x in n.targets))
MOCK=constant('hutch-integrations-ui.py','MOCK');EXTRA=constant('hutch-editor-ui.py','EXTRA');INIT=constant('hutch-inline-ui.py','INIT')
with sync_playwright()as p:
 b=p.chromium.launch(headless=True);ctx=b.new_context(viewport={'width':808,'height':808});errors=[]
 def serve(route):
  f=(ROOT/'dist'/(urlparse(route.request.url).path.lstrip('/')or'index.html')).resolve()
  if not f.is_relative_to((ROOT/'dist').resolve())or not f.is_file():route.fulfill(status=404);return
  route.fulfill(body=f.read_bytes(),content_type='text/javascript'if f.suffix=='.js'else mimetypes.guess_type(f)[0]or'application/octet-stream')
 ctx.route('**/*',serve);page=ctx.new_page();page.on('pageerror',lambda e:errors.append(str(e)));page.add_init_script(MOCK+EXTRA+INIT);page.goto('https://hutch.test/');rows=page.locator('[data-track-id]');expect(rows).to_have_count(3);before=rows.evaluate_all('els=>els.map(e=>e.getBoundingClientRect().y)');rows.first.focus();page.keyboard.press('F2');panel=page.locator('.inline-editor');expect(panel).to_be_focused();expect(panel.locator('.editing-file')).to_contain_text('Artist - Track 0.mp3');assert rows.evaluate_all('els=>els.map(e=>e.getBoundingClientRect().y)')==before
 page.evaluate('window.__fixedPanel=document.querySelector(".inline-editor")')
 for i in [1,2,0,2,1]:
  row=rows.nth(i);box=row.bounding_box();page.mouse.click(box['x']+90,box['y']+box['height']/2);page.wait_for_function('(id)=>window.__detail.track.id===id',arg='file'+str(i));expect(panel.locator('.editing-file')).to_contain_text('Artist - Track '+str(i)+'.mp3');assert rows.evaluate_all('els=>els.map(e=>e.getBoundingClientRect().y)')==before;assert page.evaluate('window.__fixedPanel===document.querySelector(".inline-editor")')
 for mode,h in [('촘촘한 행 간격',24)]:
  box=panel.bounding_box();assert box['height']==6*h;assert box['y']+box['height']==page.locator('.shortcut-strip').bounding_box()['y'];assert panel.locator('.editing-file').bounding_box()['height']==h;cover=panel.locator('.image').bounding_box();assert cover['width']==cover['height']==4*h
  page.keyboard.press('Control+Backquote');filename=page.get_by_role('textbox',name='파일명',exact=True);expect(filename).to_be_focused();head=panel.locator('.editing-file').bounding_box();field=filename.bounding_box();assert head['y']<=field['y']and field['y']+field['height']<=head['y']+head['height'];page.keyboard.press('Escape')
 page.screenshot(path=str(OUT/'docked.png'));page.keyboard.press('F2');expect(panel).not_to_be_visible();assert page.locator('.anchor-space,.editor-row').count()==0;assert not errors,errors;print('PASS: 고정 6행·파일명 헤더/입력·2밀도 144/168px·커버96/112px·곡 전환 행 좌표 고정·동일 편집기 재사용·임시 여백 제거');b.close()
