"""업데이트 알림이 레이아웃을 밀지 않고 한 번의 클릭으로 설치 명령을 보내는지 확인한다."""
from pathlib import Path
from urllib.parse import urlparse
import mimetypes
from playwright.sync_api import sync_playwright,expect
ROOT=Path('C:/WorkSpace/hutch')
exec(compile((ROOT/'tests/hutch-playback-ui.py').read_text(encoding='utf8').split('\nwith sync_playwright()')[0],'<fixtures>','exec'))
OUT=ROOT/'tests/hutch-update-ui-qa';OUT.mkdir(exist_ok=True)
UPDATES=r"""
window.__update={current:'0.1.1',latest:null,lts:null,notes:'업데이트 내용',phase:'current',downloaded:0,total:null,error:null,enabled:true};
const invokeOriginal=window.__TAURI_INTERNALS__.invoke;
window.__TAURI_INTERNALS__.invoke=async(cmd,args={})=>{
 if(cmd==='update_status')return window.__update;
 if(cmd==='update_check'){window.__calls.push({cmd,args});return window.__update;}
 if(cmd==='update_install'){window.__calls.push({cmd,args});window.__dispatch('hutch-update-state',{...window.__update,phase:'downloading',downloaded:50,total:100});return;}
 return invokeOriginal(cmd,args);
};
"""
with sync_playwright()as p:
 b=p.chromium.launch(headless=True);ctx=b.new_context(viewport={'width':808,'height':808});errors=[]
 def serve(route):
  if urlparse(route.request.url).path=='/test.wav':route.fulfill(body=buf.getvalue(),content_type='audio/wav');return
  f=(ROOT/'dist'/(urlparse(route.request.url).path.lstrip('/')or'index.html')).resolve()
  if not f.is_relative_to((ROOT/'dist').resolve())or not f.is_file():route.fulfill(status=404);return
  route.fulfill(body=f.read_bytes(),content_type='text/javascript'if f.suffix=='.js'else mimetypes.guess_type(f)[0]or'application/octet-stream')
 ctx.route('**/*',serve);page=ctx.new_page();page.on('pageerror',lambda e:errors.append(str(e)));page.add_init_script(MOCK+EXTRA+UPDATES);page.goto('https://hutch.test/');expect(page.locator('tr[data-track-id]')).to_have_count(3)
 page.wait_for_function("window.__handlers['hutch-update-state']?.length>0");before=page.locator('.command').bounding_box();expect(page.locator('.app-update')).to_have_count(0)
 page.evaluate("window.__update.latest='0.1.2';window.__update.phase='available';window.__dispatch('hutch-update-state',structuredClone(window.__update))")
 button=page.locator('.app-update');expect(button).to_be_visible();assert button.get_attribute('title').startswith('0.1.1 → 0.1.2');assert page.locator('.command').bounding_box()==before
 bb=button.bounding_box();close=page.get_by_role('button',name='최소화',exact=True).bounding_box();assert bb['x']+bb['width']<=close['x']+.5,(bb,close);assert bb['width']>=80
 page.get_by_role('button',name='환경설정',exact=True).click();page.get_by_role('navigation',name='설정 분류').get_by_role('button',name='업데이트',exact=True).click();expect(page.get_by_text('LTS 버전',exact=True)).to_be_visible();expect(page.get_by_text('미지정',exact=True)).to_be_visible();page.screenshot(path=str(OUT/'update-settings.png'))
 button.click();expect(button).to_be_disabled();expect(button).to_have_text('다운로드 50%');expect(page.locator('.update-shield')).to_be_visible();assert sum(c['cmd']=='update_install'for c in page.evaluate('window.__calls'))==1
 page.evaluate("window.__dispatch('hutch-update-state',{...window.__update,phase:'error',error:'음악 다운로드가 끝난 뒤 업데이트를 설치하세요.'})");expect(button).to_be_enabled();expect(page.locator('.update-shield')).to_have_count(0);expect(page.get_by_role('alert')).to_contain_text('음악 다운로드');assert not errors,errors
 print('PASS: 새 버전 버튼/0.1.1→0.1.2 툴팁/검색창 좌표 유지/설정 LTS 미지정/한 번 클릭 설치/진행·실패 복구');b.close()
