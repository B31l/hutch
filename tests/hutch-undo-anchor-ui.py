"""Undo 세션·아래 행 앵커·커버 3버튼/여백 붙여넣기·볼륨 hover를 검사한다."""
from pathlib import Path
from urllib.parse import urlparse
import ast,mimetypes
from playwright.sync_api import sync_playwright,expect
ROOT=Path('C:/WorkSpace/hutch');OUT=ROOT/'tests/hutch-undo-anchor-qa';OUT.mkdir(exist_ok=True)
def constant(file,name):
 tree=ast.parse((ROOT/'tests'/file).read_text(encoding='utf8'));return next(ast.literal_eval(n.value)for n in tree.body if isinstance(n,ast.Assign)and any(isinstance(x,ast.Name)and x.id==name for x in n.targets))
MOCK=constant('hutch-integrations-ui.py','MOCK');EXTRA=constant('hutch-editor-ui.py','EXTRA');INIT=constant('hutch-inline-ui.py','INIT');NATIVE=constant('hutch-editor-polish-ui.py','NATIVE')
UNDO=r'''
const command=window.__TAURI_INTERNALS__.invoke;window.__playRequests=0;window.__TAURI_INTERNALS__.invoke=async(cmd,args={})=>{
 if(cmd==='player_queue'){window.__playRequests++;return window.__tracks.map(t=>t.id);}
 if(cmd==='editor_undo'){const change=window.__history.find(c=>c.commitId===args.commitId&&!args.undone.includes(c.id));if(!change)return null;const field=Object.keys(change.after)[0];const current=['cover','tags','relations'].includes(field)?window.__detail[field]:window.__detail.track.metadata[field];if(JSON.stringify(current)!==JSON.stringify(change.after[field]))throw Error('외부 변경 충돌');if(['cover','tags','relations'].includes(field))window.__detail[field]=change.before[field];else window.__detail.track.metadata[field]=change.before[field];return [structuredClone(window.__detail),change.id];}
 return command(cmd,args);
};
'''
with sync_playwright()as p:
 b=p.chromium.launch(headless=True);ctx=b.new_context(viewport={'width':808,'height':808});errors=[]
 def serve(route):
  f=(ROOT/'dist'/(urlparse(route.request.url).path.lstrip('/')or'index.html')).resolve()
  if not f.is_relative_to((ROOT/'dist').resolve())or not f.is_file():route.fulfill(status=404);return
  route.fulfill(body=f.read_bytes(),content_type='text/javascript'if f.suffix=='.js'else mimetypes.guess_type(f)[0]or'application/octet-stream')
 ctx.route('**/*',serve);page=ctx.new_page();page.on('pageerror',lambda e:errors.append(str(e)));page.add_init_script(MOCK+EXTRA+INIT+NATIVE+UNDO);page.goto('https://hutch.test/');page.set_default_timeout(5000)
 rows=page.locator('[data-track-id]');expect(rows).to_have_count(3);rows.first.focus();page.keyboard.press('F2');panel=page.locator('.inline-editor');expect(panel).to_be_focused()
 page.keyboard.down('Control');caps=panel.locator('kbd');expect(caps).to_have_count(9);quote=panel.locator('.backquote-hint').bounding_box();one=panel.locator('kbd').filter(has_text=__import__('re').compile('^1$')).bounding_box();assert quote['x']==one['x']and quote['y']<one['y'];page.keyboard.up('Control')
 # 입력 Undo는 네이티브 입력 취소. 저장 후 Undo는 열린 세션의 변경 역순 복구.
 page.keyboard.press('Control+1');page.get_by_role('textbox',name='제목',exact=True).fill('One');page.keyboard.press('Enter');page.keyboard.press('Control+2');page.get_by_role('textbox',name='아티스트',exact=True).fill('Two');page.keyboard.press('Enter');page.keyboard.press('Control+z');expect(panel.locator('.field').nth(1).locator('.value')).to_have_text('');page.keyboard.press('Control+z');expect(panel.locator('.field').first.locator('.value')).to_have_text('Track 0')
 page.keyboard.press('Control+4');control=page.get_by_role('textbox',name='설명',exact=True);control.press('End');control.press_sequentially('temporary');page.keyboard.press('Control+z');expect(control).to_have_value('');page.keyboard.press('Escape')
 # 커버는 복사·파일·삭제 3개. 붙여넣기는 커버 옆 빈 여백 우클릭.
 panel.locator('.cover').hover();buttons=panel.locator('.cover-actions button');expect(buttons).to_have_count(3);assert buttons.evaluate_all('els=>els.map(e=>e.getAttribute("aria-label"))')==['커버 복사','커버 파일 선택','커버 삭제'];cover=panel.locator('.cover').bounding_box();page.mouse.click(cover['x']+cover['width']+6,cover['y']+8,button='right');expect(panel.locator('.image img')).to_be_visible();positions=buttons.evaluate_all('els=>els.map(e=>e.getBoundingClientRect().y)');assert len(set(positions))==1
 panel.locator('.cover').hover();page.screenshot(path=str(OUT/'cover.png'));page.keyboard.press('F2');rows.first.focus();page.keyboard.press('F2');page.keyboard.press('Control+z');expect(panel.locator('.field').first.locator('.value')).to_have_text('Track 0')
 # 아래 곡 클릭 후 같은 좌표로 두 번째 클릭해도 같은 곡을 재생한다.
 box=rows.nth(1).bounding_box();x=box['x']+90;y=box['y']+box['height']/2;page.mouse.click(x,y);page.wait_for_function("window.__detail.track.id==='file1'");after=rows.nth(1).bounding_box();assert abs(after['y']-box['y'])<.5,(box,after);page.mouse.click(x,y,click_count=2);page.wait_for_function('window.__playRequests===1');expect(page.locator('.track-info')).to_contain_text('Track 1')
 # hover 열기·클릭 음소거·얇은 세로 슬라이더·마우스 이탈 닫기.
 volume=page.get_by_role('button',name='볼륨',exact=True);volume.hover();slider=page.get_by_role('slider',name='음량');expect(slider).to_be_visible();volume.click();expect(volume).to_have_attribute('aria-pressed','true');volume.click();expect(volume).to_have_attribute('aria-pressed','false');slider.fill('35');assert page.evaluate("JSON.parse(localStorage.getItem('hutch-player-v1')).volume")==.35;bounds=slider.bounding_box();assert bounds['height']>bounds['width'];page.screenshot(path=str(OUT/'volume.png'));page.mouse.move(500,180);expect(slider).not_to_be_visible()
 assert not errors,errors;print('PASS: ` 키캡 정렬·3버튼/여백 붙여넣기·입력/저장 Undo·세션 격리·아래 행 좌표 보존/더블클릭·볼륨 hover/음소거/드래그 값')
 b.close()
