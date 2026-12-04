"""인라인 편집의 배치·키보드·저장 실패 보존을 모의 명령으로 검사한다."""
from pathlib import Path
from urllib.parse import urlparse
import ast,mimetypes
from playwright.sync_api import sync_playwright,expect
ROOT=Path('C:/WorkSpace/hutch');OUT=ROOT/'tests/hutch-inline-qa';OUT.mkdir(exist_ok=True)
def constant(file,name):
 tree=ast.parse((ROOT/'tests'/file).read_text(encoding='utf8'));return next(ast.literal_eval(n.value)for n in tree.body if isinstance(n,ast.Assign)and any(isinstance(x,ast.Name)and x.id==name for x in n.targets))
MOCK=constant('hutch-integrations-ui.py','MOCK');EXTRA=constant('hutch-editor-ui.py','EXTRA')
INIT=r'''
window.__status.root='C:/QA';window.__status.total=3;
window.__tracks.forEach((t,i)=>{t.fileName='Artist - Track '+i+'.mp3';t.metadata.title='Track '+i;});
const underlying=window.__TAURI_INTERNALS__.invoke;
window.__TAURI_INTERNALS__.invoke=async(cmd,args={})=>{if(cmd==='editor_detail'){window.__calls.push({cmd,args});window.__detail={...window.__detail,track:structuredClone(window.__tracks.find(t=>t.id===args.id)),cover:window.__cover??null};return structuredClone(window.__detail);}return underlying(cmd,args);};
'''
with sync_playwright()as p:
 b=p.chromium.launch(headless=True);ctx=b.new_context(viewport={'width':808,'height':808});errors=[]
 def serve(route):
  f=(ROOT/'dist'/(urlparse(route.request.url).path.lstrip('/')or'index.html')).resolve()
  if not f.is_relative_to((ROOT/'dist').resolve())or not f.is_file():route.fulfill(status=404);return
  route.fulfill(body=f.read_bytes(),content_type='text/javascript'if f.suffix=='.js'else mimetypes.guess_type(f)[0]or'application/octet-stream')
 ctx.route('**/*',serve);page=ctx.new_page();page.on('pageerror',lambda e:errors.append(str(e)));page.add_init_script(MOCK+EXTRA+INIT);page.goto('https://hutch.test/');page.set_default_timeout(5000)
 rows=page.locator('tr[data-track-id]');expect(rows).to_have_count(3);before=rows.nth(1).bounding_box()['y'];rows.first.focus();page.keyboard.press('F2');panel=page.locator('.inline-editor');expect(panel).to_be_visible();expect(panel).to_be_focused();expect(panel.locator('.fields .value')).to_have_count(8);assert panel.locator('input').count()==0;assert panel.bounding_box()['height']==144;assert rows.nth(1).bounding_box()['y']-before==0
 assert panel.locator('nav').bounding_box()['width']==43
 page.keyboard.down('Control');expect(panel.locator('kbd')).to_have_count(9);page.screenshot(path=str(OUT/'ctrl-hints.png'));page.keyboard.press('2');page.keyboard.up('Control');expect(page.get_by_role('textbox',name='아티스트',exact=True)).to_be_focused();expect(panel.locator('kbd')).to_have_count(0)
 page.keyboard.press('Tab');expect(page.get_by_role('textbox',name='원본 링크',exact=True)).to_be_focused();page.keyboard.press('Shift+Tab');expect(page.get_by_role('textbox',name='아티스트',exact=True)).to_be_focused();page.keyboard.press('ArrowDown');expect(page.get_by_role('textbox',name='원본 링크',exact=True)).to_be_focused();page.keyboard.press('ArrowUp');expect(page.get_by_role('textbox',name='아티스트',exact=True)).to_be_focused()
 # Esc 한 번: 변경 저장 후 닫고 행으로 복귀.
 page.get_by_role('textbox',name='아티스트',exact=True).fill('Updated Artist');page.keyboard.press('Enter');page.keyboard.press('Escape');expect(panel).not_to_be_visible();expect(rows.first).to_be_focused();expect(rows.first).to_contain_text('Updated Artist');assert rows.nth(1).bounding_box()['y']==before
 assert not any(c['cmd']=='open_track_editor'for c in page.evaluate('window.__calls'))
 # 곡 이동은 입력 밖에서. 열 때 입력에 자동 진입하지 않는다.
 page.keyboard.press('F2');expect(panel).to_be_focused();page.keyboard.press('ArrowDown');page.wait_for_function("window.__detail.track.id==='file1'");expect(panel).to_be_focused();expect(panel.locator('.fields .value').first).to_have_text('Track 1');page.keyboard.press('ArrowUp');page.wait_for_function("window.__detail.track.id==='file0'")
 page.keyboard.press('Control+1');expect(page.get_by_role('textbox',name='제목',exact=True)).to_be_focused();page.get_by_role('textbox',name='제목',exact=True).fill('FAIL');page.keyboard.press('Enter');expect(panel).to_be_visible();expect(panel.get_by_role('alert')).to_contain_text('저장 실패');expect(page.get_by_role('textbox',name='제목',exact=True)).to_have_value('FAIL');page.get_by_role('textbox',name='제목',exact=True).fill('Saved title');page.keyboard.press('Enter');page.keyboard.press('Escape');expect(panel).not_to_be_visible()
 rows.nth(1).click(button='right');page.get_by_role('menuitem',name='메타데이터 열기').click();expect(panel).to_be_focused();expect(panel.locator('input')).to_have_count(0)
 panel.get_by_role('button',name='태그',exact=True).click();page.keyboard.press('Tab');expect(page.get_by_role('textbox',name='태그',exact=True)).to_be_focused();page.get_by_role('textbox',name='태그',exact=True).fill('test-tag');page.keyboard.press('Enter');expect(panel.locator('.logical')).to_contain_text('test-tag');page.keyboard.press('Escape');expect(panel).not_to_be_visible()
 # 2열4행 규격과 포커스 잃었을 때 Ctrl 안내 해제.
 rows.first.focus();page.keyboard.press('F2');page.keyboard.down('Control');page.evaluate("window.dispatchEvent(new Event('blur'))");expect(panel.locator('kbd')).to_have_count(0);page.keyboard.up('Control');page.screenshot(path=str(OUT/'inline.png'))
 # 맨 아래에서 위 키를 연달아 눌러도 두 곡 모두 이동한다.
 page.keyboard.press('Escape');rows.nth(2).focus();page.keyboard.press('F2');page.keyboard.press('ArrowUp');page.keyboard.press('ArrowUp');page.wait_for_function("window.__detail.track.id==='file0'");expect(panel).to_be_focused();expect(rows.first.locator('td')).to_have_count(5);expect(rows.nth(1).locator('td')).to_have_count(5)
 assert panel.evaluate('(e)=>getComputedStyle(e).backgroundColor')=='rgb(255, 255, 255)'
 expect(panel.locator('nav button').first).to_have_text('ID3');assert panel.locator('nav button').nth(1).locator('svg').count()==1
 # 커버 크기와 도구는 hover에서만 표시한다.
 page.keyboard.press('Escape');page.evaluate("window.__cover='data:image/svg+xml,'+encodeURIComponent('<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"80\" height=\"80\"><rect width=\"80\" height=\"80\" fill=\"gray\"/></svg>')");rows.first.focus();page.keyboard.press('F2');expect(panel.locator('.image img')).to_be_visible();page.mouse.move(600,400);assert panel.locator('.image-size').count()==0;panel.locator('.cover').hover();expect(panel.locator('.cover-size')).to_have_text('80 × 80');assert panel.locator('.cover-actions').evaluate('(e)=>getComputedStyle(e).opacity')=='1';page.screenshot(path=str(OUT/'refined.png'))
 # 행 간격에 따라 전체 5줄·커버 4줄, 테두리 사방·좌우 이격을 검사한다.
 for name,h in [('촘촘한 행 간격',24)]:
  expect(panel).to_be_visible();box=panel.bounding_box();assert box['height']==h*6;art=panel.locator('.image').bounding_box();assert art['height']==art['width']==h*4;assert box['x']==8 and box['x']+box['width']==808-8
  borders=panel.evaluate('(e)=>{const s=getComputedStyle(e);return [s.borderTopWidth,s.borderBottomWidth,s.borderLeftWidth,s.borderRightWidth]}');assert borders==['1px']*4
  assert panel.locator('nav button[aria-current]').evaluate('(e)=>getComputedStyle(e).boxShadow')=='none'
 # Ctrl 안내가 라벨/입력 좌표를 바꾸지 않는다. F2는 입력 중에도 한 번으로 저장·닫기.
 value=panel.locator('.field .value').first;old=value.bounding_box();page.keyboard.down('Control');assert value.bounding_box()==old;page.keyboard.up('Control');page.keyboard.press('Control+1');page.get_by_role('textbox',name='제목',exact=True).fill('F2 saved');page.keyboard.press('F2');expect(panel).not_to_be_visible();expect(rows.first).to_contain_text('F2 saved');expect(rows.first).to_be_focused();page.keyboard.press('F2');expect(panel).to_be_visible();page.keyboard.press('F2');expect(panel).not_to_be_visible()
 # 보기 모드 클릭은 선택만, 편집 중 클릭은 저장 후 새 곡 편집. 실패하면 원래 곡을 유지.
 rows.nth(1).click();expect(panel).not_to_be_visible();rows.first.focus();page.keyboard.press('F2');page.keyboard.press('Control+2');page.get_by_role('textbox',name='아티스트',exact=True).fill('Click saved');rows.nth(1).click();page.wait_for_function("window.__detail.track.id==='file1'");expect(panel).to_be_focused();assert any(c['cmd']=='editor_save' and c['args']['edit']['value']=='Click saved'for c in page.evaluate('window.__calls'))
 page.keyboard.press('Control+1');page.get_by_role('textbox',name='제목',exact=True).fill('FAIL');rows.nth(2).click();expect(panel.get_by_role('alert')).to_contain_text('저장 실패');assert page.evaluate('window.__detail.track.id')=='file1';expect(rows.nth(1)).to_have_attribute('aria-selected','true');page.get_by_role('textbox',name='제목',exact=True).fill('Fixed');page.keyboard.press('Enter');expect(panel).to_be_focused()
 # 영역 Enter는 재생, 입력 Enter는 저장. 버튼 Enter는 버튼의 동작을 유지한다.
 page.evaluate("()=>{window.__queueRequests=0;const call=window.__TAURI_INTERNALS__.invoke;window.__TAURI_INTERNALS__.invoke=(cmd,args)=>{if(cmd==='player_queue'){window.__queueRequests++;return Promise.resolve(window.__tracks.map(t=>t.id));}return call(cmd,args)}}")
 page.keyboard.press('Enter');page.wait_for_function('window.__queueRequests===1');expect(panel).to_be_visible();page.keyboard.press('Control+4');page.get_by_role('textbox',name='설명',exact=True).fill('Description');page.keyboard.press('Enter');assert page.evaluate('window.__queueRequests')==1;expect(panel).to_be_focused()
 assert page.evaluate('document.documentElement.scrollWidth<=innerWidth');assert not errors,errors
 print('PASS: F2 비입력 포커스·행×5 확장·행×4 커버·전체 테두리·F2 토글·Ctrl1~8·Tab/ShiftTab·Esc1회·이전/다음 곡·저장 실패 보존·태그·우클릭·키캡 해제')
 b.close()
