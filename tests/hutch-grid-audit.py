"""하단 고정 6행 편집기와 목록 좌표 안정성을 검사한다."""
from pathlib import Path
from urllib.parse import urlparse
import ast,mimetypes
from playwright.sync_api import sync_playwright,expect
ROOT=Path('C:/WorkSpace/hutch');OUT=ROOT/'tests/hutch-grid-qa';OUT.mkdir(exist_ok=True)
def constant(file,name):
 tree=ast.parse((ROOT/'tests'/file).read_text(encoding='utf8'));return next(ast.literal_eval(n.value)for n in tree.body if isinstance(n,ast.Assign)and any(isinstance(x,ast.Name)and x.id==name for x in n.targets))
MOCK=constant('hutch-integrations-ui.py','MOCK');EXTRA=constant('hutch-editor-ui.py','EXTRA');INIT=constant('hutch-inline-ui.py','INIT')

import json
NATIVE=constant('hutch-editor-polish-ui.py','NATIVE');COVERS=constant('hutch-bulk-cover-ui.py','COVERS')
measure="""els=>els.map(e=>{const r=e.getBoundingClientRect(),s=getComputedStyle(e);let text=null;const n=[...e.childNodes].find(n=>n.nodeType===3&&n.textContent.trim());if(n){const range=document.createRange();range.selectNodeContents(n);const b=range.getBoundingClientRect();text={x:b.x,y:b.y,height:b.height};}return{x:r.x,y:r.y,width:r.width,height:r.height,cx:r.x+r.width/2,cy:r.y+r.height/2,font:s.fontFamily,size:s.fontSize,weight:s.fontWeight,line:s.lineHeight,textInset:parseFloat(s.paddingLeft)+parseFloat(s.borderLeftWidth),padding:s.padding,border:s.borderWidth,color:s.color,text};})"""
report={'cases':[],'failures':[],'scope':'Chromium + mock Tauri; CSS pixels; actual Windows DPI and OS font fallback not asserted'}
def check(condition,detail):
 if not condition:report['failures'].append(detail)
def near(a,b):return abs(a-b)<.02
def same_boxes(a,b):return all(near(a[k],b[k])for k in ['x','y','width','height'])
with sync_playwright()as p:
 b=p.chromium.launch(headless=True)
 for width,height,dpr in [(808,808,1),(808,700,1.25),(680,650,1.5)]:
  ctx=b.new_context(viewport={'width':width,'height':height},device_scale_factor=dpr);errors=[]
  def serve(route):
   f=(ROOT/'dist'/(urlparse(route.request.url).path.lstrip('/')or'index.html')).resolve()
   if not f.is_relative_to((ROOT/'dist').resolve())or not f.is_file():route.fulfill(status=404);return
   route.fulfill(body=f.read_bytes(),content_type='text/javascript'if f.suffix=='.js'else mimetypes.guess_type(f)[0]or'application/octet-stream')
  ctx.route('**/*',serve);page=ctx.new_page();page.on('pageerror',lambda e:errors.append(str(e)));page.add_init_script(MOCK+EXTRA+INIT+NATIVE+COVERS);page.goto('https://hutch.test/');page.set_default_timeout(5000)
  rows=page.locator('tr[data-track-id]');expect(rows).to_have_count(3)
  case={'viewport':[width,height],'dpr':dpr,'densities':[]};prefix=f'{width}x{height}@{dpr}'
  shell=page.locator('.titlebar,.workspace-nav,.shortcut-strip,.player-bar,.status').evaluate_all(measure);case['shell']=shell
  check([v['height']for v in shell]==[40,32,22,64,24],prefix+' shell heights')
  check(near(shell[2]['y']+22,shell[3]['y'])and near(shell[3]['y']+64,shell[4]['y']),prefix+' bottom sections touch')
  title=page.locator('.brand,.command,.window-controls').evaluate_all(measure);check(all(near(v['cy'],20)for v in title),prefix+' title centers')
  buttons=page.locator('.transport button,.tools>button,.volume>button').evaluate_all(measure);check(all(v['width']==v['height']==28 for v in buttons),prefix+' player buttons');check(len(set(round(v['cy'],3)for v in buttons))==1,prefix+' player button center')
  for mode in ['간단히 보기','자세히 보기']:
   page.get_by_role('button',name=mode,exact=True).click()
   cells=page.locator('thead th,tbody tr[data-track-id]:first-of-type td').evaluate_all(measure);count=2 if mode=='간단히 보기'else 5
   check(len(cells)==count*2,prefix+mode+' cell count')
   if len(cells)==count*2:check(all(near(cells[i]['x'],cells[i+count]['x'])and near(cells[i]['width'],cells[i+count]['width'])for i in range(count)),prefix+mode+' th/td columns')
  for name,h in [('촘촘한 행 간격',24)]:
   rows.first.focus();page.keyboard.press('F2');panel=page.locator('.inline-editor');expect(panel).to_be_focused();tag=prefix+'/'+str(h)
   entry={'row':h,'table':page.locator('thead tr,tbody tr[data-track-id]').evaluate_all(measure)};fields=panel.locator('.fields .field').evaluate_all(measure);labels=panel.locator('.fields .field>span').evaluate_all(measure);values=panel.locator('.fields .value').evaluate_all(measure);art=panel.locator('.image').evaluate_all(measure)[0];bounds=panel.evaluate_all(measure)[0];foot=panel.locator('footer').evaluate_all(measure)[0]
   actions=panel.locator('.editor-locate,.editor-close').evaluate_all(measure);check(near(actions[0]['cy'],actions[1]['cy'])and near(actions[0]['width'],actions[1]['width'])and near(actions[0]['height'],actions[1]['height']),tag+' editor header button dimensions/center');check(near(actions[0]['cx'],panel.locator('nav').bounding_box()['x']+panel.locator('nav').bounding_box()['width']/2),tag+' locator nav column');check(near(actions[1]['x']+actions[1]['width'],bounds['x']+bounds['width']-1),tag+' editor close right edge');check(bounds['height']==h*6 and art['width']==art['height']==h*4,tag+' editor/cover size');check(near(bounds['x'],8)and near(bounds['x']+bounds['width'],width-8),tag+' border margin')
   check(len(set(v['color']for v in labels))==1 and all(v['size']=='11px'for v in labels),tag+' labels color/size')
   check(all(v['size']=='13px'for v in values),tag+' values font size')
   for i in range(8):
    col=i//4;row=i%4;check(near(fields[i]['x'],fields[col*4]['x'])and near(values[i]['x'],values[col*4]['x']),tag+f' field {i} column')
    check(near(fields[i]['y'],art['y']+row*h)and near(fields[i]['height'],h),tag+f' field {i} row')
    check(near(labels[i]['cy'],values[i]['cy']),tag+f' field {i} label/value centers')
    page.keyboard.press('Control+'+str(i+1));control=page.get_by_role('textbox',name=['제목','아티스트','원본 링크','설명','앨범','앨범 아티스트','연도','트랙 번호'][i],exact=True);new=control.evaluate_all(measure)[0]
    check(same_boxes(values[i],new),tag+f' field {i} view/input rectangle')
    check(all(values[i][k]==new[k]for k in ['font','size','weight','line','padding','border']),tag+f' field {i} view/input text metrics');page.keyboard.press('Escape')
   check(near(art['y']+art['height'],foot['y']),tag+' cover/footer boundary')
   panel.locator('.cover').hover();actions=panel.locator('.cover-actions button').evaluate_all(measure);check(all(v['width']==v['height']==26 for v in actions),tag+' cover buttons');check(all(near(v['cy'],art['cy'])for v in actions),tag+' cover button center')
   # filename text start vs table value and filename input text start
   filename=panel.locator('.filename-value>span').evaluate_all(measure)[0];tabletext=rows.first.locator('.file-value>span').evaluate_all(measure)[0];page.keyboard.press('Control+Backquote');fileinput=page.get_by_role('textbox',name='파일명',exact=True).evaluate_all(measure)[0];entry['filename']={'view':filename,'table':tabletext,'input':fileinput};check(near(filename['text']['x'],tabletext['text']['x']),tag+' filename table/editor start');check(near(filename['text']['x'],fileinput['x']+fileinput['textInset']),tag+' filename view/input start');page.keyboard.press('Escape')
   rows.nth(1).click(modifiers=['Control']);expect(panel.locator('.editing-file')).to_contain_text('2곡');bulk_fields=panel.locator('.field').evaluate_all(measure);bulk_values=panel.locator('.fields .value').evaluate_all(measure);bulk_labels=panel.locator('.fields .field>span').evaluate_all(measure)
   check(all(same_boxes(a,c)for a,c in zip(fields,bulk_fields)),tag+' single/bulk field geometry');check(all(same_boxes(a,c)for a,c in zip(values,bulk_values)),tag+' single/bulk value geometry');check([v['color']for v in labels]==[v['color']for v in bulk_labels],tag+' single/bulk label colors')
   check(panel.locator('.unavailable svg').count()==3 and panel.locator('.field.unavailable .value').all_text_contents()==['','',''],tag+' lock-only fields')
   check(near(panel.locator('.image').bounding_box()['x'],art['x']),tag+' single/bulk cover x')
   # no horizontal overflow in metadata panel, labels and values cannot overlap
   check(panel.evaluate('(e)=>e.scrollWidth<=e.clientWidth'),tag+' editor overflow')
   check(all(label['x']+label['width']<=v['x']+.02 for label,v in zip(bulk_labels,bulk_values)),tag+' label/value overlap')
   page.keyboard.down('Control');caps=panel.locator('kbd:visible').evaluate_all(measure);check(len(caps)==5,tag+' bulk hints count');check(all(not(a['x']<v['x']+v['width']and a['x']+a['width']>v['x']and a['y']<v['y']+v['height']and a['y']+a['height']>v['y'])for a in caps for v in bulk_values),tag+' hints overlap');page.keyboard.up('Control')
   page.screenshot(path=str(OUT/f'grid-{width}-{height}-{h}.png'));entry.update({'fields':fields,'labels':labels,'values':values,'cover':art,'footer':foot});case['densities'].append(entry);page.keyboard.press('F2');rows.first.click()
  page.get_by_role('button',name='환경설정',exact=True).click();expect(page.locator('.connections')).to_be_visible();heads=page.locator('.connections h2,.connections h1').evaluate_all(measure);check(near(heads[0]['y'],heads[1]['y']),prefix+' settings heading top')
  setting_buttons=page.locator('.connections nav button,.connections .actions button').evaluate_all(measure);check(all(v['height']==28 and v['size']=='13px'for v in setting_buttons),prefix+' settings button dimensions/font')
  check(page.evaluate('document.documentElement.scrollWidth<=innerWidth'),prefix+' app overflow');case['settings']=setting_buttons;case['errors']=errors;check(not errors,prefix+' JS errors '+str(errors));report['cases'].append(case);ctx.close()
 b.close()
(OUT/'grid-measurements.json').write_text(json.dumps(report,ensure_ascii=False,indent=2),encoding='utf8');print(json.dumps({'cases':len(report['cases']),'failures':report['failures']},ensure_ascii=False));assert not report['failures'],report['failures']
