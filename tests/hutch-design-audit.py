"""현재 인라인 UI의 실제 좌표·테마 대비·편집/큐 경계 동작을 추가 점검한다."""
from pathlib import Path
from urllib.parse import urlparse
import ast,mimetypes,json,math,time
from playwright.sync_api import sync_playwright,expect
ROOT=Path('C:/WorkSpace/hutch');OUT=ROOT/'tests/hutch-audit-qa';OUT.mkdir(exist_ok=True)
def constant(file,name):
 tree=ast.parse((ROOT/'tests'/file).read_text(encoding='utf8'));return next(ast.literal_eval(n.value)for n in tree.body if isinstance(n,ast.Assign)and any(isinstance(x,ast.Name)and x.id==name for x in n.targets))
MOCK=constant('hutch-integrations-ui.py','MOCK');EXTRA=constant('hutch-editor-ui.py','EXTRA');INIT=constant('hutch-inline-ui.py','INIT')
report={'geometry':[],'contrast':{},'findings':[]}
def lum(hex):
 rgb=[int(hex[i:i+2],16)/255 for i in (1,3,5)];rgb=[v/12.92 if v<=.04045 else ((v+.055)/1.055)**2.4 for v in rgb];return sum(v*w for v,w in zip(rgb,[.2126,.7152,.0722]))
with sync_playwright()as p:
 b=p.chromium.launch(headless=True);ctx=b.new_context(viewport={'width':808,'height':808});errors=[]
 def serve(route):
  f=(ROOT/'dist'/(urlparse(route.request.url).path.lstrip('/')or'index.html')).resolve()
  if not f.is_relative_to((ROOT/'dist').resolve())or not f.is_file():route.fulfill(status=404);return
  route.fulfill(body=f.read_bytes(),content_type='text/javascript'if f.suffix=='.js'else mimetypes.guess_type(f)[0]or'application/octet-stream')
 ctx.route('**/*',serve);page=ctx.new_page();page.on('pageerror',lambda e:errors.append(str(e)));page.add_init_script(MOCK+EXTRA+INIT);page.goto('https://hutch.test/');page.set_default_timeout(5000)
 rows=page.locator('tr[data-track-id]');expect(rows).to_have_count(3);rows.first.focus();page.keyboard.press('F2');panel=page.locator('.inline-editor');expect(panel).to_be_focused()
 for name,h in [('촘촘한 행 간격',24),('기본 행 간격',28)]:
  page.get_by_role('button',name=name,exact=True).click();bounds=panel.bounding_box();cover=panel.locator('.image').bounding_box();foot=panel.locator('footer').bounding_box();assert bounds['height']==6*h and cover['height']==4*h
  shifts=[]
  for i in range(1,9):
   old=panel.locator('.fields .field').nth(i-1).locator('.value').bounding_box();page.keyboard.press('Control+'+str(i));control=page.get_by_role('textbox',name=['제목','아티스트','원본 링크','설명','앨범','앨범 아티스트','연도','트랙 번호'][i-1],exact=True);new=control.bounding_box();delta={k:round(new[k]-old[k],3)for k in ['x','y','width','height']};assert not any(delta.values()),delta;shifts.append(delta);page.keyboard.press('Escape')
  boxes=panel.locator('.fields .field').evaluate_all('els=>els.map(e=>e.getBoundingClientRect().toJSON())');assert all(box['y']+box['height']<=foot['y']+.01 for box in boxes);assert cover['y']+cover['height']<=foot['y']+.01
  report['geometry'].append({'rowHeight':h,'editorHeight':bounds['height'],'coverSize':cover['width'],'maxEditShift':max(abs(v)for d in shifts for v in d.values())})
 for theme,color in [('amber','#a66a16'),('orange','#b85c24'),('teal','#237a78'),('slate','#526fa3'),('violet','#795b9e')]:
  page.evaluate('(theme)=>document.documentElement.dataset.accent=theme',theme);ratio=round(1.05/(lum(color)+.05),2);report['contrast'][theme]=ratio
  if ratio<4.5:report['findings'].append({'kind':'contrast','theme':theme,'ratio':ratio})
 page.evaluate("document.documentElement.dataset.accent='violet'");page.screenshot(path=str(OUT/'design-current.png'))
 # 입력 중 체크박스 클릭도 다른 동작이므로 먼저 저장되어야 한다.
 panel.get_by_role('button',name='태그',exact=True).click();page.keyboard.press('Tab');page.get_by_role('textbox',name='태그',exact=True).fill('gate-checkbox');count=page.evaluate("window.__calls.filter(c=>c.cmd==='editor_save').length");panel.get_by_role('checkbox',name='우클릭 최근 값',exact=True).click();page.wait_for_timeout(150);saved=page.evaluate("window.__calls.filter(c=>c.cmd==='editor_save').length")>count;report['checkboxSavesFirst']=saved
 if not saved:report['findings'].append({'kind':'save-gate','detail':'체크박스 클릭이 입력 저장을 우회함'})
 page.keyboard.press('Escape');page.keyboard.press('Escape');expect(panel).not_to_be_visible()
 # 열린 큐에서 외부 메타데이터 변경 반영.
 page.add_init_script("localStorage.setItem('hutch-player-v1',JSON.stringify({id:'file0',info:window.__tracks[0],position:0}));localStorage.setItem('hutch-player-queue-v1',JSON.stringify({queue:['file0','file1','file2'],originalQueue:['file0','file1','file2']}));const savedCall=window.__TAURI_INTERNALS__.invoke;window.__TAURI_INTERNALS__.invoke=(cmd,args)=>cmd==='player_track'?Promise.resolve(structuredClone(window.__tracks.find(t=>t.id===args.id))):cmd==='player_cover'?Promise.resolve(null):savedCall(cmd,args)");page.reload();page.get_by_role('button',name='재생 대기열',exact=True).click();expect(page.locator('.queue-scroll')).to_contain_text('Track 0');page.evaluate("window.__tracks[0].metadata.title='Changed while queue open';window.__dispatch('hutch-library-changed',{...window.__status,phase:'idle',changed:1})");page.wait_for_timeout(200);fresh='Changed while queue open' in page.locator('.queue-scroll').inner_text();report['openQueueRefreshes']=fresh
 if not fresh:report['findings'].append({'kind':'stale-cache','detail':'열린 대기열의 기존 곡 정보가 변경 이벤트 뒤에도 남음'})
 report['errors']=errors;assert not errors,errors;assert report['checkboxSavesFirst'];assert report['openQueueRefreshes'];(OUT/'design-extra.json').write_text(json.dumps(report,ensure_ascii=False,indent=2),encoding='utf8');print(json.dumps(report,ensure_ascii=False));b.close()
