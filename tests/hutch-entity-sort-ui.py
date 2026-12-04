"""곡 수 표시·정렬 우선순위·저장·아티스트 원형을 검증한다."""
from pathlib import Path
ROOT=Path('C:/WorkSpace/hutch')
exec(compile((ROOT/'tests/hutch-entities-ui.py').read_text(encoding='utf8').split('with sync_playwright()')[0],'<entity-fixtures>','exec'))
SORT=r"""
const sortCall=window.__TAURI_INTERNALS__.invoke;
window.__TAURI_INTERNALS__.invoke=async(cmd,args={})=>{if(cmd==='entity_list')return [{key:'album2',name:'C',artist:'A',year:2025,count:2,durationMs:1000,coverIds:[]},{key:'album1',name:'A',artist:'A',year:2026,count:2,durationMs:1000,coverIds:[]},{key:'album3',name:'B',artist:'A',year:2026,count:5,durationMs:1000,coverIds:[]}];return sortCall(cmd,args.kind==='artist'&&cmd==='entity_detail'?{...args,key:'artistA'}:args);};
"""
with sync_playwright()as p:
 b=p.chromium.launch(headless=True);ctx=b.new_context(viewport={'width':808,'height':808});errors=[]
 def serve(route):
  f=(ROOT/'dist'/(urlparse(route.request.url).path.lstrip('/')or'index.html')).resolve()
  if not f.is_relative_to((ROOT/'dist').resolve())or not f.is_file():route.fulfill(status=404);return
  route.fulfill(body=f.read_bytes(),content_type='text/javascript'if f.suffix=='.js'else mimetypes.guess_type(f)[0]or'application/octet-stream')
 ctx.route('**/*',serve);page=ctx.new_page();page.on('pageerror',lambda e:errors.append(str(e)));page.add_init_script(MOCK+EXTRA+INIT+ENTITIES+SORT);page.goto('https://hutch.test/');page.set_default_timeout(5000);nav=page.get_by_role('navigation',name='주 탐색');nav.get_by_role('button',name='앨범',exact=True).click();expect(page.locator('.entity-card')).to_have_count(3)
 assert page.locator('.card-heading strong').all_text_contents()==['A','B','C'];assert page.locator('.song-count').count()==0;assert page.locator('.entity-play').first.get_attribute('title')=='재생';box=page.locator('.entity-play').first.bounding_box();assert box['width']==box['height']==64;page.get_by_role('button',name='곡 수순',exact=True).click();assert page.locator('.card-heading strong').all_text_contents()==['B','A','C'];assert all(x['height']==64 for x in page.locator('.entity-open').evaluate_all('(es)=>es.map(e=>({height:e.getBoundingClientRect().height}))'))
 nav.get_by_role('button',name='아티스트',exact=True).click();expect(page.locator('.entity-card')).to_have_count(3);assert page.locator('.card-heading strong').all_text_contents()==['A','B','C'];page.get_by_role('button',name='곡 수순',exact=True).click();page.locator('.entity-open').nth(1).click();expect(page.locator('.large-art .artist')).to_be_visible();assert page.locator('.large-art .artist').evaluate('(e)=>getComputedStyle(e).borderRadius')=='50%';page.get_by_role('button',name='목록으로 돌아가기',exact=True).click();page.reload();nav.get_by_role('button',name='앨범',exact=True).click();expect(page.locator('.entity-card')).to_have_count(3);expect(page.get_by_role('button',name='곡 수순',exact=True)).to_have_attribute('aria-pressed','true');assert page.locator('.card-heading strong').all_text_contents()==['B','A','C'];assert page.evaluate('document.documentElement.scrollWidth<=innerWidth');assert not errors,errors;page.screenshot(path=str(OUT/'entity-count-sort.png'));print('PASS: 곡 수 표기·이름순·곡 수 내림차순/동률 이름순·종류별 저장·상세 원형·64px 행 유지');b.close()
