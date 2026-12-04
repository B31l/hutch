"""5만 곡 큐·200개 목록 DOM에서 모의 IPC 렌더링과 캐시 재사용을 계측한다."""
from pathlib import Path
from urllib.parse import urlparse
import ast,mimetypes,json
from playwright.sync_api import sync_playwright,expect
ROOT=Path('C:/WorkSpace/hutch');OUT=ROOT/'tests/hutch-audit-qa';OUT.mkdir(exist_ok=True)
def constant(file,name):
 tree=ast.parse((ROOT/'tests'/file).read_text(encoding='utf8'));return next(ast.literal_eval(n.value)for n in tree.body if isinstance(n,ast.Assign)and any(isinstance(x,ast.Name)and x.id==name for x in n.targets))
MOCK=constant('hutch-integrations-ui.py','MOCK');EXTRA=constant('hutch-editor-ui.py','EXTRA')
INIT=r'''
window.__status.root='C:/QA';window.__status.total=50000;window.__tracks=Array.from({length:200},(_,i)=>({...window.__tracks[0],id:'file'+i,fileName:'Track '+i+'.mp3',metadata:{...window.__tracks[0].metadata,title:'Track '+i}}));
localStorage.setItem('hutch-player-v1',JSON.stringify({id:'file0',info:window.__tracks[0],position:0}));const ids=Array.from({length:50000},(_,i)=>'file'+i);localStorage.setItem('hutch-player-queue-v1',JSON.stringify({queue:ids,originalQueue:ids}));
const previous=window.__TAURI_INTERNALS__.invoke;window.__coverCalls=0;window.__TAURI_INTERNALS__.invoke=(cmd,args)=>{if(cmd==='player_track')return Promise.resolve(structuredClone(window.__tracks.find(t=>t.id===args.id)));if(cmd==='player_cover'){window.__coverCalls++;return Promise.resolve(null);}if(cmd==='editor_detail')return Promise.resolve({...window.__detail,track:window.__tracks.find(t=>t.id===args.id)});return previous(cmd,args);};
new MutationObserver(()=>{if(!window.__listMs&&document.querySelector('[data-track-id]'))window.__listMs=performance.now();if(window.__editStart&&!window.__editMs&&document.querySelectorAll('.inline-editor .fields .value').length===8)window.__editMs=performance.now()-window.__editStart;}).observe(document,{childList:true,subtree:true});
'''
with sync_playwright()as p:
 b=p.chromium.launch(headless=True);ctx=b.new_context(viewport={'width':808,'height':808})
 def serve(route):
  f=(ROOT/'dist'/(urlparse(route.request.url).path.lstrip('/')or'index.html')).resolve()
  if not f.is_relative_to((ROOT/'dist').resolve())or not f.is_file():route.fulfill(status=404);return
  route.fulfill(body=f.read_bytes(),content_type='text/javascript'if f.suffix=='.js'else mimetypes.guess_type(f)[0]or'application/octet-stream')
 ctx.route('**/*',serve);page=ctx.new_page();page.add_init_script(MOCK+EXTRA+INIT);page.goto('https://hutch.test/');expect(page.locator('[data-track-id]')).to_have_count(200);page.locator('[data-track-id]').first.focus();page.evaluate('window.__editStart=performance.now()');page.keyboard.press('F2');page.wait_for_function('window.__editMs>0');page.keyboard.press('F2')
 page.get_by_role('button',name='재생 대기열',exact=True).click();expect(page.locator('.queue-scroll button')).to_have_count(12);before=page.evaluate('window.__coverCalls');page.get_by_role('button',name='재생 대기열',exact=True).click()
 for _ in range(20):page.get_by_role('button',name='재생 대기열',exact=True).click();expect(page.locator('.queue-scroll button')).to_have_count(12);page.get_by_role('button',name='재생 대기열',exact=True).click()
 after=page.evaluate('window.__coverCalls');assert before==after
 session=ctx.new_cdp_session(page);session.send('Performance.enable');session.send('HeapProfiler.collectGarbage');metrics={v['name']:v['value']for v in session.send('Performance.getMetrics')['metrics']}
 result={'queueSize':50000,'listDomRows':200,'queueDomRows':12,'mockListReadyMs':round(page.evaluate('window.__listMs'),2),'mockEditorReadyMs':round(page.evaluate('window.__editMs'),2),'additionalCoverCallsFor20Reopens':after-before,'chromiumJsHeapMiBAfterGC':round(metrics['JSHeapUsedSize']/1048576,2),'scope':'headless Chromium + mock IPC; native memory and real file IO excluded'};(OUT/'render-perf.json').write_text(json.dumps(result,ensure_ascii=False,indent=2),encoding='utf8');print(json.dumps(result));b.close()
