"""상단 알림·NAV 점·블록 작업줄과 하단 진행률을 검증한다."""
from pathlib import Path
ROOT=Path('C:/WorkSpace/hutch')
exec(compile((ROOT/'tests/hutch-downloads-ui.py').read_text(encoding='utf8').split('\nwith sync_playwright()')[0],'<fixtures>','exec'))
with sync_playwright() as p:
 b=p.chromium.launch(headless=True);ctx=b.new_context(viewport={'width':808,'height':808});errors=[]
 def serve(route):
  f=(ROOT/'dist'/(urlparse(route.request.url).path.lstrip('/')or'index.html')).resolve()
  if not f.is_relative_to((ROOT/'dist').resolve())or not f.is_file():route.fulfill(status=404);return
  route.fulfill(body=f.read_bytes(),content_type='text/javascript'if f.suffix=='.js'else mimetypes.guess_type(f)[0]or'application/octet-stream')
 ctx.route('**/*',serve);page=ctx.new_page();page.on('pageerror',lambda e:errors.append(str(e)));page.add_init_script(MOCK+EXTRA+INIT+ENTITIES+DOWNLOADS);page.goto('https://hutch.test/');page.set_default_timeout(6000)
 nav=page.get_by_role('navigation',name='주 탐색');tab=nav.get_by_role('button',name='다운로드',exact=True);expect(tab.locator('.download-dot')).to_be_visible();assert tab.locator('.download-dot').evaluate('(e)=>getComputedStyle(e).position')=='absolute';before=nav.get_by_role('button',name='이력',exact=True).bounding_box()
 tab.click();view=page.get_by_role('region',name='다운로드',exact=True);expect(view.locator('.current')).to_have_count(1);expect(view.get_by_role('button',name='블록 삭제',exact=True)).to_be_visible();expect(view.get_by_role('button',name='라이브러리로 이동',exact=True)).to_be_visible();assert not view.locator('.overall,.block-summary').count();expect(page.locator('.status')).to_contain_text('다운로드 3 / 4');expect(page.locator('.status')).to_contain_text('현재 블록 1 / 2')
 # 진행 중에도 버튼 너비와 목록 위치가 변하지 않는다.
 button=view.get_by_role('button',name='라이브러리로 이동',exact=True);width=button.bounding_box()['width'];listbox=view.locator('.list-area').bounding_box();page.evaluate("window.__dispatch('hutch-download-import-progress',{blockId:window.__blocks[0].id,done:1,total:3})");expect(page.locator('.status')).to_contain_text('이동 1 / 3');assert button.bounding_box()['width']==width;assert view.locator('.list-area').bounding_box()==listbox
 # 기존 다중 초안 경고로 일시 알림을 만들고, 입력을 가로채거나 레이아웃을 바꾸지 않는지 확인한다.
 view.locator('[data-download-id="d0"]').click();view.locator('[data-download-id="d1"]').click(modifiers=['Control']);panel=view.locator('.inline-editor');panel.locator('.field').filter(has=page.locator('span',has_text='아티스트')).first.locator('.value').click();panel.get_by_role('textbox',name='아티스트',exact=True).fill('임시');page.keyboard.press('Enter');page.get_by_role('button',name='환경설정',exact=True).click();toast=page.locator('.toast');expect(toast).to_be_visible();host=page.locator('.toasts');assert host.evaluate('(e)=>getComputedStyle(e).pointerEvents')=='none';box=host.bounding_box();assert abs(box['x']+box['width']/2-404)<1;assert box['y']==40;assert view.locator('.list-area').bounding_box()==listbox;page.screenshot(path=str(OUT/'download-toolbar-top-notice.png'));expect(toast).to_have_count(0,timeout=3500)
 # 점 표시가 사라져도 다음 NAV의 x/y는 그대로다.
 page.reload();tab=nav.get_by_role('button',name='다운로드',exact=True);expect(tab.locator('.download-dot')).to_be_visible();page.evaluate("window.__blocks=[];window.__dispatch('hutch-downloads-changed',null)");expect(tab.locator('.download-dot')).to_have_count(0);assert nav.get_by_role('button',name='이력',exact=True).bounding_box()==before;assert not errors,errors;assert page.evaluate('document.documentElement.scrollWidth<=innerWidth');print('PASS: 한 줄 블록 작업·상태줄 진행·NAV 점 비점유·상단 알림 위치/2초 해제/입력 통과');b.close()
