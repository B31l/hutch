"""합성 WAV로 상시 재생·위치 복원·입력 규칙과 상단 옵션을 검증한다."""
from pathlib import Path
from urllib.parse import urlparse
import ast,mimetypes,wave,io
from playwright.sync_api import sync_playwright,expect
ROOT=Path(__file__).resolve().parents[1];OUT=Path(__file__).parent/'hutch-playback-qa';OUT.mkdir(exist_ok=True)
tree=ast.parse((ROOT/'tests/hutch-integrations-ui.py').read_text(encoding='utf8'));MOCK=next(ast.literal_eval(n.value)for n in tree.body if isinstance(n,ast.Assign)and any(isinstance(x,ast.Name)and x.id=='MOCK'for x in n.targets))
EXTRA='''
window.__status.root='C:/QA';window.__status.total=3;
window.__tracks.forEach((t,i)=>{t.metadata.durationMs=8000;t.fileName='Track '+i+'.wav';t.metadata.title='Track '+i;});
const basePlayerInvoke=window.__TAURI_INTERNALS__.invoke;
window.__TAURI_INTERNALS__.invoke=async(cmd,args={})=>{
 if(cmd==='player_track'){window.__calls.push({cmd,args});return structuredClone(window.__tracks.find(t=>t.id===args.id));}
 if(cmd==='player_queue'){window.__calls.push({cmd,args});return window.__tracks.map(t=>t.id);}
 if(cmd==='player_cover')return null;
 return basePlayerInvoke(cmd,args);
};
const NativeAudio=window.Audio;window.Audio=function(...args){const audio=new NativeAudio(...args);window.__audio=audio;return audio;};window.__playCalls=0;const basePlay=HTMLMediaElement.prototype.play;
HTMLMediaElement.prototype.play=function(){window.__playCalls++;return basePlay.call(this);};
'''
buf=io.BytesIO()
with wave.open(buf,'wb')as wav:wav.setnchannels(1);wav.setsampwidth(2);wav.setframerate(8000);wav.writeframes(b'\0\0'*8000*8)
with sync_playwright()as p:
 b=p.chromium.launch(headless=True);ctx=b.new_context(viewport={'width':808,'height':808});errors=[]
 def serve(route):
  path=urlparse(route.request.url).path
  if path=='/test.wav':
   data=buf.getvalue();range_header=route.request.headers.get('range','');headers={'Accept-Ranges':'bytes'}
   if range_header:
    start,end=range_header.removeprefix('bytes=').split('-');start=int(start or 0);end=min(len(data)-1,int(end) if end else len(data)-1);headers['Content-Range']=f'bytes {start}-{end}/{len(data)}';route.fulfill(status=206,body=data[start:end+1],headers=headers,content_type='audio/wav')
   else:route.fulfill(body=data,headers=headers,content_type='audio/wav')
   return
  f=(ROOT/'dist'/(path.lstrip('/')or'index.html')).resolve()
  if not f.is_relative_to((ROOT/'dist').resolve())or not f.is_file():route.fulfill(status=404);return
  route.fulfill(body=f.read_bytes(),content_type='text/javascript'if f.suffix=='.js'else mimetypes.guess_type(f)[0]or'application/octet-stream')
 ctx.route('**/*',serve);page=ctx.new_page();page.on('pageerror',lambda e:errors.append(str(e)));page.add_init_script(MOCK+EXTRA);page.goto('https://hutch.test/');page.set_default_timeout(5000);bar=page.get_by_role('region',name='음악 재생바');expect(bar).to_be_visible();expect(page.get_by_role('button',name='재생',exact=True)).to_be_disabled();expect(bar).to_contain_text('곡 선택');empty=bar.bounding_box();page.screenshot(path=str(OUT/'initial.png'))
 assert page.locator('.command').bounding_box()['width']<=300
 nav=page.locator('.workspace-nav').bounding_box();assert nav['y']==40 and nav['width']>200
 opts=page.locator('.view-options button');assert opts.count()==2;assert opts.evaluate_all('(els)=>els.every(e=>e.querySelector("svg")&&e.textContent.trim()==="")')
 hint=page.locator('.shortcut-strip').bounding_box();status=page.locator('.status').bounding_box();assert hint['y']+hint['height']==empty['y'];assert empty['y']+empty['height']==status['y']
 row=page.locator('tbody tr').first;row.click();assert page.evaluate('window.__playCalls')==0;assert not any(c['cmd']=='open_track_editor'for c in page.evaluate('window.__calls'))
 row.press('F2');page.wait_for_function("window.__calls.some(c=>c.cmd==='editor_detail')");page.keyboard.press('Escape');page.evaluate('window.__calls=[]');row.press('Enter');expect(page.get_by_role('button',name='일시정지',exact=True)).to_be_visible();expect(bar).to_contain_text('Track 0');assert not any(c['cmd']=='open_track_editor'for c in page.evaluate('window.__calls'))
 expect(page.get_by_role('slider',name='재생 위치')).to_be_enabled();page.get_by_role('slider',name='재생 위치').fill('3');page.get_by_role('button',name='일시정지',exact=True).click();expect(page.get_by_role('button',name='재생',exact=True)).to_be_visible();page.wait_for_function("JSON.parse(localStorage.getItem('hutch-player-v1')).position>=3")
 saved=page.evaluate("JSON.parse(localStorage.getItem('hutch-player-v1'))");assert saved['id']=='file0';page.reload();expect(bar).to_contain_text('Track 0');expect(page.get_by_role('button',name='재생',exact=True)).to_be_visible();page.wait_for_function("Number(document.querySelector('.seek').value)>=3");assert page.evaluate('window.__playCalls')==0;assert bar.bounding_box()['height']==empty['height']
 page.evaluate('window.__calls=[]');page.locator('tbody tr').nth(1).dblclick();expect(bar).to_contain_text('Track 1');expect(page.get_by_role('button',name='일시정지',exact=True)).to_be_visible();assert not any(c['cmd']=='open_track_editor'for c in page.evaluate('window.__calls'));page.locator('tbody tr').nth(1).click(button='right');page.get_by_role('menuitem',name='메타데이터 열기').click();page.wait_for_function("window.__calls.some(c=>c.cmd==='editor_detail')");page.keyboard.press('Escape')
 page.get_by_role('button',name='다음 곡',exact=True).click();expect(bar).to_contain_text('Track 2');page.get_by_role('button',name='재생 대기열',exact=True).click();expect(page.get_by_role('region',name='재생 대기열 목록')).to_contain_text('3');player_calls=page.evaluate('window.__playCalls');page.locator('.queue-scroll button').first.click();assert page.evaluate('window.__playCalls')==player_calls;page.locator('.queue-scroll button').first.dblclick();page.wait_for_function(f'window.__playCalls>{player_calls}');expect(page.locator('.queue .playing-mark')).to_be_visible();page.locator('.queue-scroll button').first.press('F2');page.wait_for_function("window.__calls.some(c=>c.cmd==='editor_detail')");page.keyboard.press('Escape');assert page.locator('.queue .marker').count()==0
 for mode in ['one','all']:page.get_by_role('button',name='반복',exact=True).click();expect(page.get_by_role('button',name='반복',exact=True)).to_have_attribute('data-mode',mode)
 # 마지막 곡 자연 종료 → 첫 곡. 현재 곡이 큐 첫 행 및 선택 표시를 함께 갱신한다.
 page.locator('tbody tr').nth(2).dblclick();expect(bar).to_contain_text('Track 2');page.get_by_role('button',name='재생 대기열',exact=True).click();page.evaluate("window.__audio.pause();window.__audio.dispatchEvent(new Event('ended'))");expect(bar).to_contain_text('Track 0');expect(page.locator('.queue-scroll button').first).to_have_attribute('aria-current','true');expect(page.locator('.queue-scroll button').first).to_have_attribute('aria-selected','true')
 # 한 곡 반복은 자연 종료에만 적용. 수동 다음은 다른 곡으로 이동한다.
 page.get_by_role('button',name='반복',exact=True).click();page.evaluate("window.__audio.pause();window.__audio.dispatchEvent(new Event('ended'))");expect(bar).to_contain_text('Track 0');page.get_by_role('button',name='다음 곡',exact=True).click();expect(bar).to_contain_text('Track 1');page.get_by_role('button',name='반복',exact=True).click()
 # 셔플은 한 주기 동안 중복 없이 이동하고 같은 순서로 순환한다.
 page.get_by_role('button',name='셔플',exact=True).click();order=page.evaluate("JSON.parse(localStorage.getItem('hutch-player-queue-v1')).queue");assert len(set(order))==3 and order[0]=='file1'
 for expected_id in order[1:]+order[:1]:
  page.get_by_role('button',name='다음 곡',exact=True).click();page.wait_for_function('(id)=>JSON.parse(localStorage.getItem("hutch-player-v1")).id===id',arg=expected_id)
 page.get_by_role('button',name='셔플',exact=True).click();assert page.evaluate("JSON.parse(localStorage.getItem('hutch-player-queue-v1')).queue")==['file0','file1','file2']
 page.get_by_role('button',name='볼륨',exact=True).click();expect(page.get_by_role('slider',name='음량')).to_be_visible();vol=page.get_by_role('slider',name='음량').bounding_box();assert vol['height']>vol['width'];page.evaluate("()=>{window.__queueWrites=0;const set=Storage.prototype.setItem;Storage.prototype.setItem=function(k,v){if(k==='hutch-player-queue-v1')window.__queueWrites++;return set.call(this,k,v)}}");page.get_by_role('slider',name='음량').fill('35');assert page.evaluate("JSON.parse(localStorage.getItem('hutch-player-v1')).volume")==.35;assert page.evaluate('window.__queueWrites')==0
 page.get_by_role('button',name='환경설정',exact=True).click();expect(bar).to_be_visible();assert bar.bounding_box()['height']==empty['height'];page.get_by_role('button',name='일시정지',exact=True).click()
 assert page.evaluate("!document.dispatchEvent(new KeyboardEvent('keydown',{key:'F3',bubbles:true,cancelable:true}))")
 assert page.evaluate("!document.dispatchEvent(new KeyboardEvent('keydown',{key:'p',ctrlKey:true,bubbles:true,cancelable:true}))")
 assert page.evaluate("document.dispatchEvent(new KeyboardEvent('keydown',{key:'F12',bubbles:true,cancelable:true}))")
 assert page.evaluate("document.dispatchEvent(new KeyboardEvent('keydown',{key:'c',ctrlKey:true,bubbles:true,cancelable:true}))")
 assert page.evaluate("document.dispatchEvent(new KeyboardEvent('keydown',{key:'r',ctrlKey:true,shiftKey:true,bubbles:true,cancelable:true}))")
 assert page.evaluate("document.dispatchEvent(new KeyboardEvent('keydown',{key:'p',ctrlKey:true,shiftKey:true,bubbles:true,cancelable:true}))")
 page.get_by_role('navigation',name='주 탐색').get_by_role('button',name='로컬 파일',exact=True).click();page.mouse.click(400,20);page.screenshot(path=str(OUT/'player.png'));assert not errors,errors;print('PASS: 초기/복원 레이아웃·자동 재생 없음·재생/편집 분리·탐색 중 재생·탐색/큐/볼륨·아이콘 옵션·단축키 차단과 예외');b.close()
