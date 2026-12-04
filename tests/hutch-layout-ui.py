"""실제 렌더링 좌표와 계산된 간격을 역할별로 기록한다. 음악·계정은 모의한다."""
from pathlib import Path
from urllib.parse import urlparse
import ast,mimetypes,json,re
from playwright.sync_api import sync_playwright,expect
ROOT=Path(__file__).resolve().parents[1];OUT=Path(__file__).parent/'hutch-layout-qa';OUT.mkdir(exist_ok=True)
def constant(name,file):
 tree=ast.parse(file.read_text(encoding='utf8'));return next(ast.literal_eval(n.value)for n in tree.body if isinstance(n,ast.Assign)and any(isinstance(x,ast.Name)and x.id==name for x in n.targets))
MOCK=constant('MOCK',ROOT/'tests/hutch-integrations-ui.py');EXTRA=constant('EXTRA',ROOT/'tests/hutch-editor-ui.py')
measure='''els=>els.map(e=>{const r=e.getBoundingClientRect(),s=getComputedStyle(e);return {text:(e.getAttribute('aria-label')||e.textContent||'').trim().slice(0,32),x:r.x,y:r.y,width:r.width,height:r.height,padding:s.padding,margin:s.margin,lineHeight:s.lineHeight,fontSize:s.fontSize,display:s.display};})'''
with sync_playwright()as p:
 b=p.chromium.launch(headless=True);ctx=b.new_context(viewport={'width':808,'height':808});errors=[]
 def serve(route):
  f=(ROOT/'dist'/(urlparse(route.request.url).path.lstrip('/')or'index.html')).resolve()
  if not f.is_relative_to((ROOT/'dist').resolve())or not f.is_file():route.fulfill(status=404);return
  route.fulfill(body=f.read_bytes(),content_type='text/javascript'if f.suffix=='.js'else mimetypes.guess_type(f)[0]or'application/octet-stream')
 ctx.route('**/*',serve);page=ctx.new_page();page.on('pageerror',lambda e:errors.append(str(e)));page.add_init_script(MOCK+"window.__status.root='C:/QA';");page.goto('https://hutch.test/');expect(page.locator('tbody tr')).to_have_count(3)
 report={}
 def sample(name,selectors):report[name]={key:page.locator(sel).evaluate_all(measure)for key,sel in selectors.items()}
 sample('files',{'shell':'.titlebar,.workspace-nav,.shortcut-strip,.player-bar,.status','nav':'nav[aria-label="주 탐색"] button,.view-options button,.nav-tools>button','table':'thead th,tbody tr:first-child td','controls':'.transport button,.tools>button,.volume>button','text':'.metadata strong,.metadata small,.time,.shortcut-strip'})
 page.get_by_role('button',name='환경설정',exact=True).click();expect(page.get_by_role('heading',name='로컬 파일 연동')).to_be_visible();sample('settings-files',{'heading':'.connections h1,.connections h2','nav':'.connections nav button','fields':'.connections dt,.connections dd','buttons':'.connections .actions button','container':'.connections nav,.connections main'})
 editor=ctx.new_page();editor.on('pageerror',lambda e:errors.append(str(e)));editor.set_viewport_size({'width':400,'height':500});editor.add_init_script(MOCK+EXTRA);editor.goto('https://hutch.test/?editor=1');expect(editor.locator('.field')).to_have_count(9)
 report['editor']={key:editor.locator(sel).evaluate_all(measure)for key,sel in {'header':'header,header button,nav,nav button','fields':'.field,.field .value','footer':'.menu-actions,.menu-actions button,.file-meta,footer','gaps':'.identity,main,.badges'}.items()}
 field=editor.locator('.field').filter(has=editor.locator('span',has_text='제목')).first;before=field.locator('.value').bounding_box();field.locator('.value').click();after=editor.get_by_role('textbox',name='제목',exact=True).bounding_box();report['editor-mode-shift']={k:after[k]-before[k]for k in ['x','y','width','height']};editor.keyboard.press('Escape');editor.screenshot(path=str(OUT/'editor-before.png'))
 # 역할별 규격과 같은 행의 중심선 검사.
 def heights(values,expected):assert all(abs(v['height']-expected)<.01 for v in values),values
 heights(report['settings-files']['nav'],28);heights(report['settings-files']['buttons'],28)
 heights(report['files']['controls'],28);assert len({round(v['y']+v['height']/2,2)for v in report['files']['controls']})==1
 assert all(v['height']in[20,28,31]for v in report['files']['nav'])
 assert not any(report['editor-mode-shift'].values());assert report['editor']['footer'][0]['height']==32;assert report['editor']['footer'][-1]['height']==28
 heads=report['settings-files']['heading'];assert heads[0]['y']==heads[1]['y']
 for dt,dd in zip(report['settings-files']['fields'][::2],report['settings-files']['fields'][1::2]):assert dt['y']==dd['y']
 cells=report['files']['table'];assert all(cells[i]['x']==cells[i+5]['x'] and cells[i]['width']==cells[i+5]['width']for i in range(5))
 # 좁은 작업 영역, 긴 메타데이터, 다른 언어에서도 바깥 가로 넘침을 막는다.
 page.get_by_role('navigation',name='주 탐색').get_by_role('button',name='로컬 파일',exact=True).click();expect(page.locator('tbody tr')).to_have_count(3)
 page.evaluate("window.__tracks[0].fileName='아주 긴 파일명 '.repeat(40)+'.mp3';window.__tracks[0].metadata.title='Long title '.repeat(50);window.__dispatch('hutch-library-changed',{...window.__status,phase:'idle',changed:1})")
 report['responsive']=[]
 for width in [808,680,480]:
  page.set_viewport_size({'width':width,'height':650});expect(page.locator('tbody tr')).to_have_count(3);assert page.evaluate('document.documentElement.scrollWidth<=innerWidth')
  controls=page.locator('.transport button,.tools>button,.volume>button').evaluate_all('els=>els.map(e=>{const r=e.getBoundingClientRect();return [r.width,r.height,r.y+r.height/2]})');assert len(set(tuple(v)for v in controls))==1
  bbox=page.locator('.player-bar').bounding_box();assert bbox['height']==64;report['responsive'].append({'width':width,'playerHeight':bbox['height'],'overflow':False})
 for name in ['파일명','제목','아티스트','원본 링크','설명','앨범','앨범 아티스트','연도','트랙 번호']:
  field=editor.locator('.field').filter(has=editor.locator('span',has_text=name)).filter(has=editor.locator('.value')).first
  # 라벨의 부분 일치는 다른 항목을 포함할 수 있으므로 입력 후 aria-label로 재확인한다.
  exact=editor.locator('.field').filter(has=editor.locator('span').filter(has_text=re.compile('^'+re.escape(name)+'$'))).first
  old=exact.locator('.value').bounding_box();exact.locator('.value').click();box=editor.get_by_role('textbox',name=name,exact=True).bounding_box();assert all(abs(box[k]-old[k])<.01 for k in ['x','y','width','height']),(name,old,box);editor.keyboard.press('Escape')
 # 다수 자동완성 후보는 하단 필드에서 위쪽으로 열고 입력 X좌표를 유지한다.
 editor.evaluate("()=>{const invoke=window.__TAURI_INTERNALS__.invoke;window.__TAURI_INTERNALS__.invoke=(cmd,args)=>cmd==='editor_suggestions'?Promise.resolve(Array.from({length:8},(_,i)=>['Artist '+i,8-i])):invoke(cmd,args);}")
 artist=editor.locator('.field').filter(has=editor.locator('span').filter(has_text=re.compile('^앨범 아티스트$'))).first;artist.locator('.value').click();control=editor.get_by_role('textbox',name='앨범 아티스트',exact=True);control.fill('A');expect(editor.locator('.suggestions li')).to_have_count(8)
 popup=editor.locator('.suggestions').bounding_box();bounds=editor.locator('main').bounding_box();input_box=control.bounding_box();assert popup['y']>=bounds['y'] and popup['y']+popup['height']<=input_box['y'] and popup['x']==input_box['x'];editor.keyboard.press('Escape')
 # 설정도 좁은 작업 영역에서 바깥 가로 넘침 없이 동작한다.
 for width in [808,680,480]:
  page.set_viewport_size({'width':width,'height':650});page.get_by_role('button',name='환경설정',exact=True).click();expect(page.get_by_role('heading',name='로컬 파일 연동')).to_be_visible();assert page.evaluate('document.documentElement.scrollWidth<=innerWidth')
  sizes=page.locator('.connections nav button,.connections .actions button').evaluate_all('els=>els.map(e=>e.getBoundingClientRect().height)');assert all(h==28 for h in sizes)
  page.get_by_role('navigation',name='주 탐색').get_by_role('button',name='로컬 파일',exact=True).click()
 page.set_viewport_size({'width':808,'height':808});page.screenshot(path=str(OUT/'files-after.png'));editor.screenshot(path=str(OUT/'editor-after.png'))
 report['errors']=errors;assert not errors,errors;(OUT/'measurements.json').write_text(json.dumps(report,ensure_ascii=False,indent=2),encoding='utf8');print('PASS: 자동완성 경계·설정 반응형·역할별 높이·중심선·열 X좌표·설정 제목/값 정렬·전 필드 편집 전환·808/680/480px 넘침 검사');b.close()
