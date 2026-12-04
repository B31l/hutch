"""HUTCH 연동 UI. 실제 음악 대신 Tauri 명령을 메모리로 대체한다."""
from pathlib import Path
from urllib.parse import urlparse
import mimetypes,json
from playwright.sync_api import sync_playwright,expect
ROOT=Path(__file__).resolve().parents[1];OUT=Path(__file__).parent/'hutch-integration-qa';OUT.mkdir(exist_ok=True)
MOCK=r'''
window.isTauri=true;window.__calls=[];window.__callbacks={};window.__handlers={};let callback=0;
window.__status={root:null,phase:'idle',total:0,missing:0,conflicts:0,pending:0,changed:0,lastSync:0,message:''};
window.__dispatch=(event,payload)=>{for(const id of window.__handlers[event]??[])window.__callbacks[id]?.({event,id,payload});};
window.__tracks=Array.from({length:3},(_,i)=>({id:'file'+i,path:'C:/QA/Music/'+i+'.wav',fileName:['첫째.wav','둘째.wav','셋째.wav'][i],metadata:{title:['첫째','둘째','셋째'][i],artist:'아티스트',album:'앨범',albumArtist:'아티스트',year:2026,trackNumber:i+1,description:'',durationMs:120000},conflict:false,readError:null}));
window.__TAURI_EVENT_PLUGIN_INTERNALS__={unregisterListener(){}};
window.__TAURI_INTERNALS__={metadata:{currentWindow:{label:'main'},currentWebview:{label:'main',windowLabel:'main'}},convertFileSrc:path=>'https://hutch.test/test.wav',transformCallback:f=>{const id=++callback;window.__callbacks[id]=f;return id;},unregisterCallback(){},invoke:async(cmd,args={})=>{
 window.__calls.push({cmd,args});
 if(cmd==='plugin:event|listen'){(window.__handlers[args.event]??=[]).push(args.handler);return args.handler;}
 if(cmd==='plugin:window|is_maximized')return false;
 if(cmd==='entity_list')return [];
 if(cmd==='library_likes')return window.__liked??[];
 if(cmd==='library_status')return structuredClone(window.__status);
 if(cmd==='library_index'){const q=(args.query??'').toLowerCase();return window.__status.root?window.__tracks.filter(t=>JSON.stringify(t).toLowerCase().includes(q)).map(t=>({id:t.id,name:t.fileName})):[];}
 if(cmd==='library_rows')return args.ids.map(id=>structuredClone(window.__tracks.find(t=>t.id===id))).filter(Boolean);
 if(cmd==='library_tracks'){const q=(args.query??'').toLowerCase();return window.__status.root?window.__tracks.filter(t=>JSON.stringify(t).toLowerCase().includes(q)).slice(args.offset??0,(args.offset??0)+201):[];}
 if(cmd==='plugin:dialog|open')return 'C:/QA/Music';
 if(cmd==='library_set_folder'){window.__status={...window.__status,root:args.path,phase:'scanning'};setTimeout(()=>{window.__status={...window.__status,phase:'idle',total:args.path?window.__tracks.length:0,changed:3,lastSync:Date.now()};window.__dispatch('hutch-library-changed',window.__status);},100);return structuredClone(window.__status);}
 if(cmd.startsWith('plugin:opener|'))return;
 return null;
}};
'''
with sync_playwright() as p:
 browser=p.chromium.launch(headless=True);errors=[]
 def serve(route):
  url=urlparse(route.request.url)
  if url.hostname=='www.youtube.com':route.fulfill(body='<html><body>Test player</body></html>',content_type='text/html');return
  file=(ROOT/'dist'/(url.path.lstrip('/') or 'index.html')).resolve()
  if not file.is_relative_to((ROOT/'dist').resolve()) or not file.is_file():route.fulfill(status=404,body='Not found');return
  route.fulfill(body=file.read_bytes(),content_type='text/javascript' if file.suffix=='.js' else mimetypes.guess_type(file)[0] or 'application/octet-stream')
 def create(unconfigured=False):
  context=browser.new_context(viewport={'width':900,'height':650});context.route('**/*',serve)
  page=context.new_page();page.on('pageerror',lambda e:errors.append(str(e)));page.add_init_script(('window.__unconfigured=true;' if unconfigured else '')+MOCK);page.goto('https://hutch.test/');return page
 page=create(True)
 expect(page.get_by_role('button',name='음악 폴더 연결',exact=True)).to_be_visible()
 page.get_by_role('button',name='음악 폴더 연결',exact=True).click();expect(page.get_by_role('heading',name='로컬 파일 연동')).to_be_visible()
 page.get_by_role('button',name='폴더 연결',exact=True).click();expect(page.locator('tbody tr')).to_have_count(3)
 expect(page.locator('.toast')).to_contain_text('로컬 파일 변경 3개 반영')
 page.evaluate("window.__tracks[0].fileName='이름 변경.wav';window.__dispatch('hutch-library-changed',{...window.__status,changed:1,lastSync:Date.now()})")
 expect(page.locator('tbody tr').first).to_contain_text('이름 변경.wav')
 page.keyboard.press('Control+f');expect(page.get_by_role('textbox',name='검색 또는 URL 입력')).to_be_focused();page.get_by_role('textbox').fill('둘째');expect(page.locator('tbody tr')).to_have_count(1)
 page.get_by_role('textbox').fill('');expect(page.locator('tbody tr')).to_have_count(3)
 assert not errors,errors
 print('PASS: 폴더 연결·실시간 갱신·검색 입력 즉시 반영')
 browser.close()
