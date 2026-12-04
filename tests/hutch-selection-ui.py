"""하단 고정 6행 편집기와 목록 좌표 안정성을 검사한다."""
from pathlib import Path
from urllib.parse import urlparse
import ast,mimetypes
from playwright.sync_api import sync_playwright,expect
ROOT=Path('C:/WorkSpace/hutch');OUT=ROOT/'tests/hutch-docked-qa';OUT.mkdir(exist_ok=True)
def constant(file,name):
 tree=ast.parse((ROOT/'tests'/file).read_text(encoding='utf8'));return next(ast.literal_eval(n.value)for n in tree.body if isinstance(n,ast.Assign)and any(isinstance(x,ast.Name)and x.id==name for x in n.targets))
MOCK=constant('hutch-integrations-ui.py','MOCK');EXTRA=constant('hutch-editor-ui.py','EXTRA');INIT=constant('hutch-inline-ui.py','INIT')

BULK=r"""
window.__tracks=Array.from({length:1000},(_,i)=>({...structuredClone(window.__tracks[0]),id:'file'+i,fileName:String(i).padStart(4,'0')+'.mp3',metadata:{...window.__tracks[0].metadata,title:'Title '+i,artist:i%2?'Different':'Shared',album:'Same Album',albumArtist:'Common',year:2026}}));window.__status.total=1000;
const batchCall=window.__TAURI_INTERNALS__.invoke;
window.__TAURI_INTERNALS__.invoke=async(cmd,args={})=>{
 if(cmd==='library_index'){window.__calls.push({cmd,args});let fields=[args.sort,...['fileName','album','artist','title'].filter(v=>v!==args.sort)];return window.__tracks.filter(t=>JSON.stringify(t).toLowerCase().includes(args.query.toLowerCase())).toSorted((a,b)=>{for(const f of fields){let x=String(f==='fileName'?a.fileName:a.metadata[f]??''),y=String(f==='fileName'?b.fileName:b.metadata[f]??'');if(!x!==!y)return !x?1:-1;if(x!==y)return x<y?-1:1;}return a.id.localeCompare(b.id)}).map(t=>({id:t.id,name:t.fileName}));}
 if(cmd==='editor_bulk_prepare'){window.__calls.push({cmd,args});return args.ids.map(id=>{const t=window.__tracks.find(t=>t.id===id);return {id,values:Object.fromEntries(['title','artist','sourceUrl','description','album','albumArtist','year','trackNumber'].map(f=>[f,t.metadata[f]??null]))}});}
 if(cmd==='editor_bulk_apply'){window.__calls.push({cmd,args});for(const row of args.rows)Object.assign(window.__tracks.find(t=>t.id===row.id).metadata,args.values);return {completed:args.rows.map(r=>r.id),failed:[]};}
 return batchCall(cmd,args);
};
"""
with sync_playwright()as p:
 b=p.chromium.launch(headless=True);ctx=b.new_context(viewport={'width':808,'height':808});errors=[]
 def serve(route):
  f=(ROOT/'dist'/(urlparse(route.request.url).path.lstrip('/')or'index.html')).resolve()
  if not f.is_relative_to((ROOT/'dist').resolve())or not f.is_file():route.fulfill(status=404);return
  route.fulfill(body=f.read_bytes(),content_type='text/javascript'if f.suffix=='.js'else mimetypes.guess_type(f)[0]or'application/octet-stream')
 ctx.route('**/*',serve);page=ctx.new_page();page.on('pageerror',lambda e:errors.append(str(e)));page.add_init_script(MOCK+EXTRA+INIT+BULK);page.goto('https://hutch.test/');page.set_default_timeout(7000)
 rows=page.locator('tr[data-track-id]');expect(rows).to_have_count(200);expect(rows.first).to_have_attribute('data-track-id','file0');assert page.locator('.pagination').count()==0
 # 일반 드래그는 다중 선택하지 않으며 Ctrl 조작만 선택을 누적한다.
 rows.nth(0).click();rows.nth(1).click(modifiers=['Control']);expect(page.locator('tr[aria-selected="true"]')).to_have_count(2);expect(page.locator('.status')).to_contain_text('2곡 선택');assert page.locator('.inline-editor').count()==0
 rows.nth(1).click(button='right');menu=page.get_by_role('menu');expect(menu.get_by_role('menuitem').first).to_contain_text('메타데이터 편집 · 2곡');expect(menu.get_by_role('menuitem')).to_have_count(5);menu.get_by_role('menuitem').first.click()
 panel=page.locator('.inline-editor');expect(panel.locator('.editing-file')).to_contain_text('다중 메타데이터 편집 · 2곡');expect(panel.locator('.fields .field:visible')).to_have_count(8);expect(panel.locator('.cover')).to_have_count(1);expect(panel.locator('.file-properties')).to_have_count(0);expect(panel.locator('.fields')).to_contain_text('여러 값');expect(panel.locator('.fields')).to_contain_text('Same Album');page.screenshot(path=str(OUT/'bulk-editor.png'))
 apply=panel.get_by_role('button',name='적용',exact=True);expect(apply).to_be_disabled();panel.locator('.field').filter(has=page.locator('span',has_text='아티스트')).first.locator('.value').click();artist=page.get_by_role('textbox',name='아티스트',exact=True);artist.fill('Bulk Artist');page.keyboard.press('Enter');expect(apply).to_be_enabled();assert not any(c['cmd']=='editor_bulk_apply'for c in page.evaluate('window.__calls'));apply.click();expect(apply).to_be_disabled();expect(panel.locator('.fields')).to_contain_text('Bulk Artist');expect(panel).to_be_visible();expect(page.locator('tr[aria-selected="true"]')).to_have_count(2)
 assert page.evaluate("window.__calls.filter(c=>c.cmd==='editor_bulk_apply').at(-1).args.values")=={'artist':'Bulk Artist'}
 # 목록 전체 선택은 사용하지 않는다.
 panel.focus();page.keyboard.press('Escape');rows.first.focus();page.keyboard.press('Control+a');expect(page.locator('tr[aria-selected="true"]')).to_have_count(2)
 # Ctrl 드래그는 한 번씩만 추가/해제한다.
 rows.nth(3).click();a=rows.nth(5).bounding_box();z=rows.nth(9).bounding_box();page.keyboard.down('Control');page.mouse.move(a['x']+100,a['y']+12);page.mouse.down();page.mouse.move(z['x']+100,z['y']+12,steps=10);page.mouse.move(a['x']+100,a['y']+12,steps=10);page.mouse.up();page.keyboard.up('Control');expect(page.locator('tr[aria-selected="true"]')).to_have_count(6)
 a=rows.nth(5).bounding_box();z=rows.nth(9).bounding_box();page.keyboard.down('Control');page.mouse.move(a['x']+100,a['y']+12);page.mouse.down();page.mouse.move(z['x']+100,z['y']+12,steps=10);page.mouse.up();page.keyboard.up('Control');expect(page.locator('tr[aria-selected="true"]')).to_have_count(1)
 # 200곡 경계를 넘겨도 선택 유지, 기존 편집창에서 다중 편집으로 전환한다.
 selected=page.locator('tr[aria-selected="true"]').get_attribute('data-track-id');page.evaluate("document.querySelector('.table-scroll').scrollTop=500*24");page.wait_for_function("Number(document.querySelector('[data-track-id]').getAttribute('data-track-id').replace('file',''))>350")
 target=rows.nth(70);target.scroll_into_view_if_needed();target.click(modifiers=['Control']);expect(page.locator('.status')).to_contain_text('2곡 선택');target.click(button='right');page.get_by_role('menuitem').first.click();expect(panel.locator('.editing-file')).to_contain_text('2곡');panel.get_by_role('button',name='편집 중인 곡으로 이동').click();expect(page.locator('[data-track-id="'+selected+'"]')).to_have_attribute('aria-selected','true')
 page.keyboard.press('Escape');page.get_by_role('button',name='아티스트 오름차순').click();expect(page.locator('th[aria-sort="ascending"]')).to_contain_text('아티스트');assert page.evaluate("localStorage.getItem('hutch-list-sort')")=='artist'
 # 기존 단일 편집 모드에서도 Ctrl 선택을 마치면 동일한 창이 다중 편집으로 바뀐다.
 rows.first.click();rows.first.focus();page.keyboard.press('F2');expect(panel.locator('.fields .field:visible')).to_have_count(8);rows.nth(1).click(modifiers=['Control']);expect(panel.locator('.fields .field:visible')).to_have_count(8);expect(panel.locator('.editing-file')).to_contain_text('2곡')
 panel.locator('.fields .value:not(:disabled)').first.click();text=page.get_by_role('textbox',name='아티스트',exact=True);text.fill('Unapplied');page.keyboard.press('Control+a');assert text.evaluate('(e)=>e.selectionEnd-e.selectionStart')==len('Unapplied');page.keyboard.press('Enter');rows.nth(3).click();expect(panel.locator('.editing-file')).to_contain_text('2곡');expect(panel.locator('.fields')).to_contain_text('Unapplied');page.keyboard.press('F2');expect(panel).not_to_be_visible()
 page.screenshot(path=str(OUT/'multi-selection.png'));assert not errors,errors;print('PASS: 연속1000곡/DOM200행·Ctrl선택/드래그 추가/해제·우클릭 메뉴 교체·공통/혼합값·5항목·명시 적용·선택 유지·첫 선택 복귀·정렬 저장');b.close()
