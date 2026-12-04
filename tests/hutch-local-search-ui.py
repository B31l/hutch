"""로컬 실시간 검색·키보드 진입·IME·안전한 강조·고정 헤더 경계를 검증한다."""
from pathlib import Path
from io import BytesIO
from PIL import Image
ROOT=Path('C:/WorkSpace/hutch')
exec(compile((ROOT/'tests/hutch-entities-ui.py').read_text(encoding='utf8').split('with sync_playwright()')[0],'<fixtures>','exec'))
LOCAL=r"""
window.__tracks=Array.from({length:320},(_,i)=>({id:'file'+i,path:'C:/QA/'+i+'.mp3',fileName:'Track '+String(i).padStart(4,'0')+'.mp3',metadata:{title:'Song '+i,artist:'Artist',album:'Album',albumArtist:'Artist',year:2026,trackNumber:i+1,sourceUrl:'',description:'',durationMs:60000},conflict:false,readError:null}));
for(const i of [0,3,7]){window.__tracks[i].fileName='Number.. '+i+'.mp3';for(const k of ['title','artist','album'])window.__tracks[i].metadata[k]='Number.. '+k;}
window.__tracks[20].metadata.title='<img src=x onerror=alert(1)> [';window.__tracks[21].metadata.title='日本語';window.__status.total=320;window.__delayIndex=0;
const localCall=window.__TAURI_INTERNALS__.invoke;
window.__TAURI_INTERNALS__.invoke=async(cmd,args={})=>{
 if(cmd==='library_index'&&window.__delayIndex)await new Promise(resolve=>setTimeout(resolve,window.__delayIndex));
 if(cmd==='player_queue'){window.__calls.push({cmd,args});return window.__tracks.filter(t=>JSON.stringify(t).toLowerCase().includes((args.query??'').toLowerCase())).map(t=>t.id);}
 if(cmd==='entity_list'&&args.query==='Number..')return [{key:args.kind==='artist'?'artistA':'album1',name:args.kind==='artist'?'Number.. artist':'Number.. album',artist:'A',year:2026,count:1,durationMs:1000,coverIds:[]}];
 return localCall(cmd,args);
};
"""
with sync_playwright()as p:
 b=p.chromium.launch(headless=True);ctx=b.new_context(viewport={'width':808,'height':808});errors=[]
 def serve(route):
  if urlparse(route.request.url).path=='/test.wav':route.fulfill(body=WAV,content_type='audio/wav');return
  f=(ROOT/'dist'/(urlparse(route.request.url).path.lstrip('/')or'index.html')).resolve()
  if not f.is_relative_to((ROOT/'dist').resolve())or not f.is_file():route.fulfill(status=404);return
  route.fulfill(body=f.read_bytes(),content_type='text/javascript'if f.suffix=='.js'else mimetypes.guess_type(f)[0]or'application/octet-stream')
 ctx.route('**/*',serve);page=ctx.new_page();page.on('pageerror',lambda e:errors.append(str(e)));page.add_init_script(MOCK+EXTRA+INIT+ENTITIES+LOCAL);page.goto('https://hutch.test/');page.set_default_timeout(6000)
 rows=page.locator('tr[data-track-id]');search=page.get_by_role('textbox',name='검색 또는 URL 입력');panel=page.locator('.inline-editor');nav=page.get_by_role('navigation',name='주 탐색')
 expect(rows).to_have_count(200);expect(rows.first).to_be_focused();expect(rows.first).to_have_attribute('aria-selected','true');assert rows.first.evaluate('(e)=>getComputedStyle(e).backgroundColor')!=page.locator('.table-scroll').evaluate('(e)=>getComputedStyle(e).backgroundColor');page.keyboard.press('ArrowDown');expect(page.locator('[data-track-id="file1"]')).to_be_focused();page.keyboard.press('Enter');page.wait_for_function("window.__calls.some(x=>x.cmd==='player_queue')");page.keyboard.press('F2');expect(panel).to_be_focused();page.keyboard.press('F2');expect(panel).to_have_count(0)
 # 스크롤 후에도 헤더 좌표와 실제 경계선 색이 유지된다.
 th=page.locator('thead th').first;y=th.bounding_box()['y'];page.locator('.table-scroll').evaluate('(e)=>e.scrollTop=1600');page.wait_for_timeout(80);assert abs(th.bounding_box()['y']-y)<.1;assert 'inset' in th.evaluate('(e)=>getComputedStyle(e).boxShadow');image=Image.open(BytesIO(page.screenshot()));bottom=int(th.bounding_box()['y']+th.bounding_box()['height']-1);assert image.getpixel((80,bottom))[:3]==(208,215,222),(bottom,image.getpixel((80,bottom)));page.screenshot(path=str(OUT/'sticky-header-boundary.png'))
 page.keyboard.press('Control+f');search.fill('Number..');expect(rows).to_have_count(3);expect(search).to_be_focused();assert rows.locator('mark').count()==12;assert all(v=='Number..'for v in rows.locator('mark').all_text_contents());assert not page.locator('.search-page').count();page.keyboard.press('Escape');expect(page.locator('[data-track-id="file0"]')).to_be_focused();page.keyboard.press('ArrowDown');expect(page.locator('[data-track-id="file3"]')).to_be_focused();page.keyboard.press('F2');expect(panel).to_be_visible();expect(panel).to_contain_text('Number.. 3.mp3');page.keyboard.press('Escape');expect(panel).to_have_count(0);expect(search).to_have_value('Number..')
 # Enter는 다른 결과 페이지를 열지 않고 표의 결과에 진입한다.
 page.keyboard.press('Control+f');page.keyboard.press('Enter');expect(page.locator('[data-track-id="file3"]')).to_be_focused();assert page.locator('.files').is_visible();assert not page.locator('.search-page').count()
 nav.get_by_role('button',name='아티스트',exact=True).click();expect(page.locator('.entity-card')).to_have_count(2);assert page.locator('.entity-card mark').count()==0;page.keyboard.press('Control+f');search.fill('Number..');expect(rows).to_have_count(3);options=page.get_by_role('listbox',name='검색 및 링크 작업');expect(options.get_by_role('option',name='Number.. artist',exact=True)).to_be_visible();options.get_by_role('option',name='Number.. artist',exact=True).click();expect(page.locator('.entity-detail')).to_be_visible();expect(page.locator('.info h1')).to_have_text('A');page.wait_for_timeout(200);expect(page.locator('.entity-detail')).to_be_visible()
 page.keyboard.press('Control+f');search.fill('[');expect(rows).to_have_count(1);expect(rows.locator('mark')).to_have_text('[');search.fill('<img');expect(rows).to_have_count(1);expect(rows.locator('mark')).to_have_text('<img');assert rows.locator('img').count()==0
 search.evaluate("e=>{e.dispatchEvent(new CompositionEvent('compositionstart',{bubbles:true}));e.value='日本語';e.dispatchEvent(new InputEvent('input',{bubbles:true,isComposing:true}));e.dispatchEvent(new KeyboardEvent('keydown',{key:'Enter',isComposing:true,bubbles:true}));e.dispatchEvent(new CompositionEvent('compositionend',{bubbles:true,data:'日本語'}));}");expect(rows).to_have_count(1);expect(rows.locator('mark')).to_have_text('日本語');expect(search).to_be_focused();page.keyboard.press('Escape');expect(rows.first).to_be_focused()
 page.keyboard.press('Control+f');search.fill('NO MATCH');expect(rows).to_have_count(0);page.keyboard.press('Escape');expect(page.locator('.files')).to_be_focused();page.keyboard.press('F2');expect(panel).to_have_count(0)
 # 늦은 응답이 다시 입력 중인 사용자의 포커스를 빼앗지 않는다.
 page.evaluate('window.__delayIndex=300');page.keyboard.press('Control+f');search.fill('Number..');page.keyboard.press('Escape');page.keyboard.press('Control+f');page.wait_for_timeout(550);expect(search).to_be_focused();page.evaluate('window.__delayIndex=0');page.keyboard.press('Escape');expect(rows.first).to_be_focused();page.screenshot(path=str(OUT/'local-search-keyboard.png'))
 assert not errors,errors;assert page.evaluate('document.documentElement.scrollWidth<=innerWidth');print('PASS: 최초 행 포커스·방향키/Enter/F2·고정 헤더 경계 픽셀·로컬 즉시 검색·Esc/Enter 행 복귀·아티스트 이동 제안·리터럴/IME 강조·빈 결과·느린 응답 포커스 보호');empty= b.new_context(viewport={'width':808,'height':808});empty.route('**/*',serve);blank=empty.new_page();blank.add_init_script(MOCK+EXTRA);blank.goto('https://hutch.test/');expect(blank.get_by_role('button',name='음악 폴더 연결',exact=True)).to_be_focused();blank.keyboard.press('Enter');expect(blank.get_by_role('heading',name='로컬 파일 연동',exact=True)).to_be_visible();b.close()
