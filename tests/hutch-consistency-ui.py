"""빈 목록 정렬과 편집창 개방 후 선택 행 노출을 좌표로 검증한다."""
from pathlib import Path
ROOT=Path('C:/WorkSpace/hutch')
exec(compile((ROOT/'tests/hutch-downloads-ui.py').read_text(encoding='utf8').split('\nwith sync_playwright()')[0],'<fixtures>','exec'))
with sync_playwright() as p:
 b=p.chromium.launch(headless=True);ctx=b.new_context(viewport={'width':808,'height':808});errors=[]
 def serve(route):
  f=(ROOT/'dist'/(urlparse(route.request.url).path.lstrip('/')or'index.html')).resolve()
  if not f.is_relative_to((ROOT/'dist').resolve())or not f.is_file():route.fulfill(status=404);return
  route.fulfill(body=f.read_bytes(),content_type='text/javascript'if f.suffix=='.js'else mimetypes.guess_type(f)[0]or'application/octet-stream')
 ctx.route('**/*',serve);page=ctx.new_page();page.on('pageerror',lambda e:errors.append(str(e)))
 page.add_init_script(MOCK+EXTRA+INIT+ENTITIES+DOWNLOADS+"window.__tracks=Array.from({length:59},(_,i)=>({...window.__tracks[0],id:'file'+i,fileName:'File '+i+'.mp3'}));window.__status.total=59;")
 page.goto('https://hutch.test/');page.set_default_timeout(6000)
 rows=page.locator('tr[data-track-id]');expect(rows).to_have_count(59);viewport=page.locator('.table-scroll');panel=page.locator('.inline-editor')
 # 목록 하단/마지막 행: F2 및 우클릭 메뉴 진입 모두 편집창 위에 행 전체가 남는다.
 for entry in ['keyboard','menu']:
  viewport.evaluate('(e)=>e.scrollTop=e.scrollHeight');row=rows.last;row.focus()
  if entry=='keyboard':page.keyboard.press('F2')
  else:row.click(button='right');page.locator('.row-menu [role=menuitem]').first.click()
  expect(panel).to_be_visible();page.wait_for_timeout(80)
  r=row.bounding_box();v=viewport.bounding_box();assert r['y']>=v['y']+24-1,(entry,r,v);assert r['y']+r['height']<=v['y']+v['height']+.5,(entry,r,v)
  assert row.get_attribute('aria-selected')=='true';page.screenshot(path=str(OUT/('editor-bottom-'+entry+'.png')));page.keyboard.press('Escape');expect(panel).to_have_count(0)
 # 동일한 빈 목록은 글꼴/크기/시작 좌표가 같다.
 page.keyboard.press('Control+f');page.get_by_role('textbox',name='검색 또는 URL 입력').fill('NO SUCH FILE');empty=page.locator('.no-rows');expect(empty).to_be_visible();page.keyboard.press('Escape')
 first=empty.evaluate('(e)=>{const b=e.getBoundingClientRect(),s=getComputedStyle(e);return {x:b.x+parseFloat(s.paddingLeft),y:b.y+parseFloat(s.paddingTop),font:s.fontSize,line:s.lineHeight}}')
 page.evaluate("window.__blocks=[];window.__dispatch('hutch-downloads-changed',null)");page.get_by_role('navigation',name='주 탐색').get_by_role('button',name='다운로드',exact=True).click();empty=page.locator('.downloads>.empty');expect(empty).to_be_visible()
 second=empty.evaluate('(e)=>{const b=e.getBoundingClientRect(),s=getComputedStyle(e);return {x:b.x+parseFloat(s.paddingLeft),y:b.y+parseFloat(s.paddingTop),font:s.fontSize,line:s.lineHeight}}');assert first==second,(first,second)
 page.screenshot(path=str(OUT/'download-empty-aligned.png'));assert not errors,errors;print('PASS: 하단/마지막 행 F2·우클릭 편집 가림 방지 / 로컬·다운로드 빈 목록 x·y·글자 크기·행 높이 일치');b.close()
