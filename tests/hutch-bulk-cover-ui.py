"""하단 고정 6행 편집기와 목록 좌표 안정성을 검사한다."""
from pathlib import Path
from urllib.parse import urlparse
import ast,mimetypes
from playwright.sync_api import sync_playwright,expect
ROOT=Path('C:/WorkSpace/hutch');OUT=ROOT/'tests/hutch-docked-qa';OUT.mkdir(exist_ok=True)
def constant(file,name):
 tree=ast.parse((ROOT/'tests'/file).read_text(encoding='utf8'));return next(ast.literal_eval(n.value)for n in tree.body if isinstance(n,ast.Assign)and any(isinstance(x,ast.Name)and x.id==name for x in n.targets))
MOCK=constant('hutch-integrations-ui.py','MOCK');EXTRA=constant('hutch-editor-ui.py','EXTRA');INIT=constant('hutch-inline-ui.py','INIT')

NATIVE=constant('hutch-editor-polish-ui.py','NATIVE')
COVERS=r"""
const png='data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mP8/x8AAwMCAO+jRZkAAAAASUVORK5CYII=';window.__cover=png;window.__covers={file0:png,file1:png,file2:null};
const coverCall=window.__TAURI_INTERNALS__.invoke;
window.__TAURI_INTERNALS__.invoke=async(cmd,args={})=>{
 if(cmd==='editor_bulk_prepare')return args.ids.map((id,i)=>{const t=window.__tracks.find(t=>t.id===id);return {id,values:{...Object.fromEntries(['title','artist','sourceUrl','description','album','albumArtist','year','trackNumber'].map(f=>[f,t.metadata[f]??null])),cover:window.__covers[id]?'hash:'+window.__covers[id]:null},coverPreview:i===0?window.__covers[id]:null}});
 if(cmd==='editor_bulk_apply'){window.__calls.push({cmd,args});for(const row of args.rows){if(Object.hasOwn(args.values,'cover'))window.__covers[row.id]=args.values.cover;}return {completed:args.rows.map(r=>r.id),failed:[]};}
 return coverCall(cmd,args);
};
"""
with sync_playwright()as p:
 b=p.chromium.launch(headless=True);ctx=b.new_context(viewport={'width':808,'height':808});errors=[]
 def serve(route):
  f=(ROOT/'dist'/(urlparse(route.request.url).path.lstrip('/')or'index.html')).resolve()
  if not f.is_relative_to((ROOT/'dist').resolve())or not f.is_file():route.fulfill(status=404);return
  route.fulfill(body=f.read_bytes(),content_type='text/javascript'if f.suffix=='.js'else mimetypes.guess_type(f)[0]or'application/octet-stream')
 ctx.route('**/*',serve);page=ctx.new_page();page.on('pageerror',lambda e:errors.append(str(e)));page.add_init_script(MOCK+EXTRA+INIT+NATIVE+COVERS);page.goto('https://hutch.test/');page.set_default_timeout(6000)
 rows=page.locator('[data-track-id]');expect(rows).to_have_count(3);panel=page.locator('.inline-editor')
 for density in ['촘촘한 행 간격']:
  rows.first.click();rows.first.focus();page.keyboard.press('F2');expect(panel.locator('.image img')).to_be_visible()
  labels=panel.locator('.field>span').evaluate_all('els=>els.map(e=>getComputedStyle(e).color)');geometry=panel.locator('.field').evaluate_all('els=>els.map(e=>{const r=e.getBoundingClientRect();return [r.x,r.y,r.width,r.height]})');art=panel.locator('.image').bounding_box();height=panel.bounding_box()['height']
  rows.nth(1).click(modifiers=['Control']);expect(panel.locator('.editing-file')).to_contain_text('2곡');expect(panel.locator('.field:visible')).to_have_count(8);assert panel.locator('.field').evaluate_all('els=>els.map(e=>{const r=e.getBoundingClientRect();return [r.x,r.y,r.width,r.height]})')==geometry
  expect(panel.locator('.editing-label')).to_have_text('');expect(panel.locator('.field.unavailable .value')).to_have_count(3);assert panel.locator('.field.unavailable .value').evaluate_all('els=>els.every(e=>e.disabled)');expect(panel.locator('.field.unavailable .value svg')).to_have_count(3);assert panel.locator('.field.unavailable .value').all_text_contents()==['','',''];assert len(set(panel.locator('.field>span').evaluate_all('els=>els.map(e=>getComputedStyle(e).color)')))==1;assert panel.locator('.field>span').evaluate_all('els=>els.map(e=>getComputedStyle(e).color)')==labels;assert panel.locator('.image').bounding_box()==art;assert panel.bounding_box()['height']==height;expect(panel.locator('.image img')).to_be_visible();page.screenshot(path=str(OUT/('bulk-fixed-'+density+'.png')));page.keyboard.press('F2')
 # 커버 붙여넣기는 메모리 초안만 변경. 적용 후에만 모든 선택 곡에 기록한다.
 rows.first.click();rows.nth(1).click(modifiers=['Control']);rows.first.click(button='right');page.get_by_role('menuitem').first.click();expect(panel.locator('.image img')).to_be_visible();cover=panel.locator('.cover').bounding_box();panel.locator('.cover').hover();panel.get_by_role('button',name='커버 붙여넣기',exact=True).click();expect(panel.locator('.cover-size')).to_have_text('2 × 2')
 assert not any(c['cmd']=='editor_bulk_apply'for c in page.evaluate('window.__calls'));apply=panel.get_by_role('button',name='적용',exact=True);expect(apply).to_be_enabled();apply.click();expect(apply).to_be_disabled();assert page.evaluate('window.__covers.file0===window.__covers.file1')
 panel.locator('.cover').hover();panel.get_by_role('button',name='커버 삭제',exact=True).click();page.get_by_role('alertdialog',name='커버 삭제').get_by_role('button',name='확인',exact=True).click();expect(panel.locator('.image img')).to_have_count(0);assert page.evaluate('!!window.__covers.file0');apply.click();expect(apply).to_be_disabled();assert page.evaluate('window.__covers.file0===null&&window.__covers.file1===null')
 # 서로 다른 커버는 첫 이미지를 공통 이미지처럼 표시하지 않는다.
 page.keyboard.press('F2');page.evaluate('window.__covers.file0=window.__cover');rows.first.click();rows.nth(1).click(modifiers=['Control']);rows.first.click(button='right');page.get_by_role('menuitem').first.click();expect(panel.locator('.image')).to_have_text('여러 커버');assert panel.locator('.image').evaluate('(e)=>getComputedStyle(e).backgroundColor')=='rgb(31, 35, 40)';assert panel.locator('.image').evaluate('(e)=>getComputedStyle(e).color')!=panel.locator('.image').evaluate('(e)=>getComputedStyle(e).backgroundColor');page.screenshot(path=str(OUT/'bulk-mixed-cover.png'));panel.locator('.cover').hover();expect(panel.get_by_role('button',name='커버 삭제',exact=True)).to_be_enabled()
 # 빈 공간 우클릭은 클립보드 대신 최근 커버 사용. 재사용 설정을 허용한 경우에 적용한다.
 page.keyboard.press('F2');page.evaluate("localStorage.setItem('recent-empty','false');window.__recent.cover=window.__cover");rows.first.click();rows.first.focus();page.keyboard.press('F2');page.keyboard.press('F2');rows.first.focus();page.keyboard.press('F2');panel.locator('.cover').hover();expect(panel.locator('.cover-actions button')).to_have_count(3);expect(panel.get_by_role('button',name='커버 파일 선택')).to_have_count(0)
 before=page.evaluate("window.__native.filter(c=>c.cmd==='plugin:clipboard-manager|read_image').length");cover=panel.locator('.cover').bounding_box();page.mouse.click(cover['x']+cover['width']+8,cover['y']+cover['height']/2,button='right');page.wait_for_function("window.__native.some(c=>c.cmd==='editor_recent'&&c.args.field==='cover')");assert page.evaluate("window.__native.filter(c=>c.cmd==='plugin:clipboard-manager|read_image').length")==before
 assert not errors,errors;print('PASS: 단일/다중 8칸 좌표 동일·커버 크기/위치 동일·2밀도·커버 붙여넣기/삭제 초안과 명시 적용·혼합 커버 표시');b.close()
