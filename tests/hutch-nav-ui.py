"""아이콘 레일과 항목별 오버레이가 목록 배치를 밀지 않는지 검사한다."""

from pathlib import Path

from urllib.parse import urlparse

import ast,mimetypes

from playwright.sync_api import sync_playwright,expect

ROOT=Path(__file__).resolve().parents[1];OUT=Path(__file__).parent/'hutch-nav-qa';OUT.mkdir(exist_ok=True)

tree=ast.parse((ROOT/'tests/hutch-integrations-ui.py').read_text(encoding='utf8'));MOCK=next(ast.literal_eval(n.value) for n in tree.body if isinstance(n,ast.Assign) and any(isinstance(x,ast.Name)and x.id=='MOCK'for x in n.targets))

with sync_playwright() as p:

 b=p.chromium.launch(headless=True);ctx=b.new_context(viewport={'width':808,'height':808});errors=[]

 def serve(route):

  f=(ROOT/'dist'/(urlparse(route.request.url).path.lstrip('/')or'index.html')).resolve()

  if not f.is_relative_to((ROOT/'dist').resolve())or not f.is_file():route.fulfill(status=404);return

  route.fulfill(body=f.read_bytes(),content_type='text/javascript'if f.suffix=='.js'else mimetypes.guess_type(f)[0]or'application/octet-stream')

 ctx.route('**/*',serve);page=ctx.new_page();page.on('pageerror',lambda e:errors.append(str(e)));page.add_init_script(MOCK+"window.__status.root='C:/QA';");page.goto('https://hutch.test/');expect(page.locator('tbody tr')).to_have_count(3)

 expect(page.get_by_role('columnheader',name='길이',exact=True)).to_have_count(0);expect(page.locator('thead th')).to_have_count(5);rail=page.locator('.workspace-nav');box=rail.bounding_box();assert box['x']==0 and box['width']==808;before=page.locator('.workspace').bounding_box();assert before['x']==0

 assert rail.bounding_box()['y']==40
 before=page.locator('.workspace').bounding_box();page.get_by_role('button',name='최근',exact=True).hover();assert before==page.locator('.workspace').bounding_box()
 page.get_by_role('button',name='환경설정',exact=True).focus();page.keyboard.press('Enter');expect(page.get_by_role('heading',name='로컬 파일 연동')).to_be_visible();page.get_by_role('button',name='알림',exact=True).click();expect(page.get_by_role('region',name='알림 목록')).to_be_visible()
 assert not errors,errors;print('PASS: 길이 열 제거·상단 NAV·우측 아이콘 옵션·목록 위치 고정·키보드 및 설정/알림');b.close()

