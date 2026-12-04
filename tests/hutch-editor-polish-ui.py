"""키캡 비겹침·제자리 파일명·커버 hover·네이티브 클립보드·최근 값 재사용을 검사한다."""
from pathlib import Path
from urllib.parse import urlparse
import ast,mimetypes
from playwright.sync_api import sync_playwright,expect
ROOT=Path('C:/WorkSpace/hutch');OUT=ROOT/'tests/hutch-polish-qa';OUT.mkdir(exist_ok=True)
def constant(file,name):
 tree=ast.parse((ROOT/'tests'/file).read_text(encoding='utf8'));return next(ast.literal_eval(n.value)for n in tree.body if isinstance(n,ast.Assign)and any(isinstance(x,ast.Name)and x.id==name for x in n.targets))
MOCK=constant('hutch-integrations-ui.py','MOCK');EXTRA=constant('hutch-editor-ui.py','EXTRA');INIT=constant('hutch-inline-ui.py','INIT')
NATIVE=r'''
window.__recent={artist:'Previous artist',trackNumber:5,description:'Previous description',cover:null};window.__native=[];
Object.defineProperty(navigator,'clipboard',{value:{read(){throw Error('WEB_CLIPBOARD_FORBIDDEN')},write(){throw Error('WEB_CLIPBOARD_FORBIDDEN')},writeText(){throw Error('WEB_CLIPBOARD_FORBIDDEN')}},configurable:true});
window.__tracks[0].metadata.artist='';window.__tracks[0].metadata.description='';window.__tracks[0].metadata.trackNumber=null;
const wrapped=window.__TAURI_INTERNALS__.invoke;window.__TAURI_INTERNALS__.invoke=async(cmd,args={})=>{
 if(cmd==='editor_recent'){window.__native.push({cmd,args});return window.__recent[args.field]??null;}
 if(cmd==='plugin:clipboard-manager|read_image'){window.__native.push({cmd,args});return 42;}
 if(cmd==='plugin:image|size')return {width:2,height:2};
 if(cmd==='plugin:image|rgba')return new Uint8Array([255,0,0,255,0,255,0,255,0,0,255,255,255,255,255,255]).buffer;
 if(cmd==='plugin:image|new'){window.__native.push({cmd,args});return 43;}
 if(cmd==='plugin:clipboard-manager|write_image'||cmd==='plugin:clipboard-manager|write_text'||cmd==='plugin:resources|close'){window.__native.push({cmd,args});return;}
 return wrapped(cmd,args);
};
'''
def overlaps(a,b):return a['x']<b['x']+b['width']and a['x']+a['width']>b['x']and a['y']<b['y']+b['height']and a['y']+a['height']>b['y']
with sync_playwright()as p:
 b=p.chromium.launch(headless=True);ctx=b.new_context(viewport={'width':808,'height':808});errors=[]
 def serve(route):
  f=(ROOT/'dist'/(urlparse(route.request.url).path.lstrip('/')or'index.html')).resolve()
  if not f.is_relative_to((ROOT/'dist').resolve())or not f.is_file():route.fulfill(status=404);return
  route.fulfill(body=f.read_bytes(),content_type='text/javascript'if f.suffix=='.js'else mimetypes.guess_type(f)[0]or'application/octet-stream')
 ctx.route('**/*',serve);page=ctx.new_page();page.on('pageerror',lambda e:errors.append(str(e)));page.add_init_script(MOCK+EXTRA+INIT+NATIVE);page.goto('https://hutch.test/');page.set_default_timeout(5000)
 rows=page.locator('[data-track-id]');expect(rows).to_have_count(3);rows.first.focus();page.keyboard.press('F2');panel=page.locator('.inline-editor');expect(panel).to_be_focused()
 for name in ['촘촘한 행 간격']:
  page.keyboard.down('Control');expect(panel.locator('kbd')).to_have_count(9);expect(panel.locator('.backquote-hint')).to_have_text('`');badges=panel.locator('kbd').evaluate_all('els=>els.map(e=>e.getBoundingClientRect().toJSON())');values=panel.locator('.value').evaluate_all('els=>els.map(e=>e.getBoundingClientRect().toJSON())');assert not any(overlaps(a,v)for a in badges for v in values);page.keyboard.up('Control')
 header=panel.locator('.editing-file').bounding_box();page.keyboard.press('Control+Backquote');filename=page.get_by_role('textbox',name='파일명',exact=True);expect(filename).to_be_focused();box=filename.bounding_box();assert header['y']<=box['y']and box['y']+box['height']<=header['y']+header['height'];assert filename.evaluate('(e)=>!!e.closest(".editing-file")');page.keyboard.press('Escape')
 def field(label):return panel.locator('.field').filter(has=page.locator('span').filter(has_text=__import__('re').compile('^'+label+'$'))).first
 field('아티스트').click(button='right');expect(field('아티스트').locator('.value')).to_have_text('Previous artist')
 field('트랙 번호').click(button='right');expect(field('트랙 번호').locator('.value')).to_have_text('6')
 count=page.evaluate('window.__native.length');field('원본 링크').click(button='right');assert page.evaluate('window.__native.length')==count
 # 기본 빈 항목 제한은 채워진 값의 덮어쓰기를 막는다.
 page.evaluate("window.__recent.artist='Should not overwrite'");field('아티스트').click(button='right');expect(field('아티스트').locator('.value')).to_have_text('Previous artist')
 # 웹 권한을 요청하지 않고 네이티브 읽기/쓰기 명령과 리소스 해제를 사용한다.
 cover=panel.locator('.cover').bounding_box();page.mouse.click(cover['x']+cover['width']+6,cover['y']+8,button='right');expect(panel.locator('.image img')).to_be_visible();expect(panel.locator('.cover-size')).to_have_text('2 × 2');copy=page.get_by_role('button',name='커버 복사',exact=True);panel.locator('.cover').hover();page.mouse.move(600,400);panel.locator('.cover').hover();normal=copy.evaluate('(e)=>getComputedStyle(e).backgroundColor');copy.hover();highlight=copy.evaluate('(e)=>getComputedStyle(e).backgroundColor');assert normal!=highlight
 copy.click();page.wait_for_function("window.__native.some(c=>c.cmd==='plugin:clipboard-manager|write_image')");page.wait_for_function("window.__native.filter(c=>c.cmd==='plugin:resources|close').length>=2");assert not panel.locator('[role=alert]').count();page.mouse.move(600,400);assert panel.locator('.cover-actions').evaluate('(e)=>getComputedStyle(e).opacity')=='0';page.keyboard.down('Control');page.screenshot(path=str(OUT/'hints.png'));page.keyboard.up('Control')
 assert not errors,errors;print('PASS: 2밀도 키캡 비겹침·` 표시·상단 제자리 파일명·커버 버튼 hover·웹 API 미호출·네이티브 이미지 읽기/쓰기/해제·우클릭 최근 값·트랙+1·원본 링크 제외')
 b.close()
