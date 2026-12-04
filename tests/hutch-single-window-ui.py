"""접기·펼치기에서 동일한 창의 PlayerBar·Audio·선택 상태가 유지되는지 검증한다."""
from pathlib import Path
from urllib.parse import urlparse
import mimetypes
from playwright.sync_api import sync_playwright,expect
ROOT=Path('C:/WorkSpace/hutch')
exec(compile((ROOT/'tests/hutch-playback-ui.py').read_text(encoding='utf8').split('\nwith sync_playwright()')[0],'<fixtures>','exec'))
OUT=ROOT/'tests/hutch-single-window-qa';OUT.mkdir(exist_ok=True)
SINGLE=r"""
window.__layout={compact:false,above:true,top:720};let restoreSerial=0;const singleInvoke=window.__TAURI_INTERNALS__.invoke;
window.__TAURI_INTERNALS__.invoke=async(cmd,args={})=>{
 if(cmd==='player_window_show'){window.__calls.push({cmd,args});window.__layout={compact:true,above:true,top:720};window.__dispatch('hutch-compact-layout',window.__layout);return;}
 if(cmd==='player_window_restore'){window.__calls.push({cmd,args});window.__layout={compact:false,above:true,top:720};window.__dispatch('hutch-compact-layout',window.__layout);window.__dispatch('hutch-main-restore',++restoreSerial);return;}
 if(cmd==='player_window_panel'){window.__calls.push({cmd,args});return {above:window.__layout.above,height:window.__layout.above?window.__layout.top:808-window.__layout.top-64};}
 return singleInvoke(cmd,args);
};
"""
with sync_playwright()as p:
 b=p.chromium.launch(headless=True);ctx=b.new_context(viewport={'width':808,'height':808});errors=[]
 def serve(route):
  if urlparse(route.request.url).path=='/test.wav':route.fulfill(body=buf.getvalue(),content_type='audio/wav');return
  f=(ROOT/'dist'/(urlparse(route.request.url).path.lstrip('/')or'index.html')).resolve()
  if not f.is_relative_to((ROOT/'dist').resolve())or not f.is_file():route.fulfill(status=404);return
  route.fulfill(body=f.read_bytes(),content_type='text/javascript'if f.suffix=='.js'else mimetypes.guess_type(f)[0]or'application/octet-stream')
 ctx.route('**/*',serve);page=ctx.new_page();page.on('pageerror',lambda e:errors.append(str(e)));page.add_init_script(MOCK+EXTRA+SINGLE);page.goto('https://hutch.test/');page.set_default_timeout(6000)
 bar=page.get_by_role('region',name='음악 재생바');expect(page.locator('tr[data-track-id]')).to_have_count(3);row=page.locator('tr[data-track-id]').nth(1);row.click();row.press('Enter');expect(page.get_by_role('button',name='일시정지',exact=True)).to_be_visible();page.evaluate("window.__originalBar=document.querySelector('.player-bar');window.__originalAudio=window.__audio");before=bar.bounding_box();selected=row.get_attribute('data-track-id')
 for i in range(5):
  page.get_by_role('button',name='최소화',exact=True).click();expect(page.locator('.app')).to_have_class('app compact');assert bar.bounding_box()==before;assert page.evaluate("window.__originalBar===document.querySelector('.player-bar')&&window.__originalAudio===window.__audio");assert bar.evaluate('(e)=>getComputedStyle(e).cursor')=='move';expect(page.locator('.workspace-row')).not_to_be_visible()
  bar.dblclick(position={'x':3,'y':3});expect(page.locator('.app')).to_have_class('app');page.wait_for_function("window.__calls.some(c=>c.cmd==='player_window_finish_restore')");assert bar.bounding_box()==before;assert page.evaluate("window.__originalBar===document.querySelector('.player-bar')&&window.__originalAudio===window.__audio");expect(page.locator(f'[data-track-id="{selected}"]')).to_have_attribute('aria-selected','true')
 # 접힌 상태에서도 큐·볼륨은 바 경계에 맞닿고 시간 hover는 마스크 변경을 요청하지 않는다.
 page.get_by_role('button',name='최소화',exact=True).click()
 for above in [True,False]:
  page.evaluate(f"window.__layout={{compact:true,above:{str(above).lower()},top:{720 if above else 0}}};window.__dispatch('hutch-compact-layout',window.__layout)")
  page.get_by_role('button',name='재생 대기열',exact=True).click();q=page.get_by_role('region',name='재생 대기열 목록');expect(q).to_be_visible();bb=bar.bounding_box();qb=q.bounding_box();assert abs(qb['x']+qb['width']-808)<.5;assert abs((qb['y']+qb['height']if above else bb['y']+bb['height'])-(bb['y']if above else qb['y']))<.5,(above,qb,bb);page.get_by_role('button',name='재생 대기열',exact=True).click();page.get_by_role('button',name='볼륨',exact=True).hover();v=page.locator('.volume-menu');expect(v).to_be_visible();vb=v.bounding_box();assert abs((vb['y']+vb['height']if above else bb['y']+bb['height'])-(bb['y']if above else vb['y']))<.5,(above,vb,bb)
  page.mouse.move(2,bb['y']+3);expect(v).to_have_count(0);calls=sum(c['cmd']=='player_window_panel'for c in page.evaluate('window.__calls'));page.locator('.seek-wrap').hover();expect(page.locator('.seek-tip')).to_be_visible();page.wait_for_timeout(100);assert sum(c['cmd']=='player_window_panel'for c in page.evaluate('window.__calls'))==calls
 page.mouse.move(2,bar.bounding_box()['y']+3);page.mouse.down();page.mouse.move(20,bar.bounding_box()['y']+3);page.mouse.up();page.wait_for_function("window.__calls.some(c=>c.cmd==='player_window_drag'&&c.args.finish===true)");assert page.evaluate("window.__originalBar===document.querySelector('.player-bar')");page.screenshot(path=str(OUT/'same-window-fold.png'));bar.dblclick(position={'x':3,'y':3});expect(page.locator('.app')).to_have_class('app');assert not errors,errors;print('PASS: 5회 접기/펼치기 동일 PlayerBar·Audio·선택·좌표 유지 / 큐·볼륨 경계 / 시간 hover 무리사이즈 / 여백 드래그');b.close()
