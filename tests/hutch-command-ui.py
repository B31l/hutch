"""URL 동작·목록 필터 격리·카드 정렬 아이콘과 여백을 검증한다."""
from pathlib import Path
ROOT=Path('C:/WorkSpace/hutch')
exec(compile((ROOT/'tests/hutch-entities-ui.py').read_text(encoding='utf8').split('with sync_playwright()')[0],'<fixtures>','exec'))
with sync_playwright()as p:
 b=p.chromium.launch(headless=True);ctx=b.new_context(viewport={'width':808,'height':808});errors=[]
 def serve(route):
  f=(ROOT/'dist'/(urlparse(route.request.url).path.lstrip('/')or'index.html')).resolve()
  if not f.is_relative_to((ROOT/'dist').resolve())or not f.is_file():route.fulfill(status=404);return
  route.fulfill(body=f.read_bytes(),content_type='text/javascript'if f.suffix=='.js'else mimetypes.guess_type(f)[0]or'application/octet-stream')
 ctx.route('**/*',serve);page=ctx.new_page();page.on('pageerror',lambda e:errors.append(str(e)));page.add_init_script(MOCK+EXTRA+INIT+ENTITIES);page.goto('https://hutch.test/');page.set_default_timeout(6000);search=page.get_by_role('textbox',name='검색 또는 URL 입력');nav=page.get_by_role('navigation',name='주 탐색');options=page.get_by_role('listbox',name='검색 및 링크 작업')
 page.keyboard.press('Control+f');search.fill('https://youtu.be/X3Nob_3LHTA?list=RDX3Nob_3LHTA');expect(options.get_by_role('option',name='재생목록 대기열에 추가',exact=True)).to_be_enabled();expect(options.get_by_role('option',name='다운로드 대기열에 추가',exact=True)).to_be_enabled();page.keyboard.press('Enter');page.wait_for_function("window.__calls.some(x=>x.cmd==='download_add'&&x.args.mode==='playlist')");assert not any('youtu' in x.get('args',{}).get('query','') for x in page.evaluate('window.__calls')if x['cmd']=='library_index')
 for url in ['https://youtube.com.evil.test/watch?v=X3Nob_3LHTA','javascript:alert(1)','https://user@youtube.com/watch?v=X3Nob_3LHTA']:
  page.keyboard.press('Control+f');search.fill(url);expect(options.get_by_role('option',name='지원하지 않는 링크',exact=True)).to_be_disabled()
 search.fill('');page.keyboard.press('Escape');nav.get_by_role('button',name='앨범',exact=True).click();expect(page.locator('.entity-card')).to_have_count(2);grid=page.locator('.entity-grid');assert grid.evaluate('(e)=>getComputedStyle(e).paddingTop')=='0px';assert grid.evaluate('(e)=>getComputedStyle(e).paddingLeft')=='8px';assert page.locator('.entity-options button').all_text_contents()==['',''];expect(page.get_by_role('button',name='이름순',exact=True).locator('svg')).to_have_count(1);assert page.locator('.entity-play').first.get_attribute('title')=='재생';assert not errors,errors;print('PASS: URL 구분/검증·목록 필터 격리·외부 열기·다운로드 대기열 추가·카드 아이콘/여백 유지');b.close()
