"""하단 고정 6행 편집기와 목록 좌표 안정성을 검사한다."""
from pathlib import Path
from urllib.parse import urlparse
import ast,mimetypes
from playwright.sync_api import sync_playwright,expect
ROOT=Path('C:/WorkSpace/hutch');OUT=ROOT/'tests/hutch-docked-qa';OUT.mkdir(exist_ok=True)
def constant(file,name):
 tree=ast.parse((ROOT/'tests'/file).read_text(encoding='utf8'));return next(ast.literal_eval(n.value)for n in tree.body if isinstance(n,ast.Assign)and any(isinstance(x,ast.Name)and x.id==name for x in n.targets))
MOCK=constant('hutch-integrations-ui.py','MOCK');EXTRA=constant('hutch-editor-ui.py','EXTRA');INIT=constant('hutch-inline-ui.py','INIT')

LARGE=r"""
window.__status.total=50000;
const largeCall=window.__TAURI_INTERNALS__.invoke;
window.__TAURI_INTERNALS__.invoke=async(cmd,args={})=>{
 if(cmd==='library_index')return Array.from({length:50000},(_,i)=>({id:'file'+i,name:'Track '+i+'.mp3'}));
 if(cmd==='library_rows'){window.__calls.push({cmd,args});const rows=args.ids.map(id=>({...structuredClone(window.__tracks[0]),id,fileName:'Track '+id.slice(4)+'.mp3'}));if(window.__delay)await new Promise(resolve=>setTimeout(resolve,Number(args.ids[0].slice(4))<10000?80:10));return rows;}
 return largeCall(cmd,args);
};
"""
with sync_playwright()as p:
 b=p.chromium.launch(headless=True);ctx=b.new_context(viewport={'width':808,'height':808});errors=[]
 def serve(route):
  f=(ROOT/'dist'/(urlparse(route.request.url).path.lstrip('/')or'index.html')).resolve()
  if not f.is_relative_to((ROOT/'dist').resolve())or not f.is_file():route.fulfill(status=404);return
  route.fulfill(body=f.read_bytes(),content_type='text/javascript'if f.suffix=='.js'else mimetypes.guess_type(f)[0]or'application/octet-stream')
 ctx.route('**/*',serve);page=ctx.new_page();page.on('pageerror',lambda e:errors.append(str(e)));page.add_init_script(MOCK+EXTRA+INIT+LARGE);page.goto('https://hutch.test/');page.set_default_timeout(6000);rows=page.locator('[data-track-id]');expect(rows).to_have_count(200)
 page.evaluate("document.querySelector('.table-scroll').scrollTop=49990*24");expect(page.locator('[data-track-id="file49999"]')).to_be_attached();expect(rows).to_have_count(200)
 page.evaluate("window.__delay=true;document.querySelector('.table-scroll').scrollTop=1000*24");page.wait_for_function("window.__calls.some(c=>c.cmd==='library_rows'&&Number(c.args.ids[0].slice(4))<10000&&Number(c.args.ids[0].slice(4))>100)")
 page.evaluate("document.querySelector('.table-scroll').scrollTop=30000*24");expect(page.locator('[data-track-id="file30000"]')).to_be_attached();page.wait_for_timeout(130);expect(page.locator('[data-track-id="file30000"]')).to_be_attached();expect(rows).to_have_count(200)
 assert max(len(c['args']['ids'])for c in page.evaluate('window.__calls')if c['cmd']=='library_rows')==200
 assert not errors,errors;print('PASS: 5만곡 전체 스크롤·끝곡 접근·최대200행 상세/DOM·지연 응답 역전 방지');b.close()
