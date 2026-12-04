"""주문 블록·기존 편집기·미리듣기·재시도·확인 후 편입/휴지통 UI를 가상 명령으로 검증한다."""
from pathlib import Path
ROOT=Path('C:/WorkSpace/hutch')
exec(compile((ROOT/'tests/hutch-entities-ui.py').read_text(encoding='utf8').split('with sync_playwright()')[0],'<fixtures>','exec'))
DOWNLOADS=r"""
window.__dlCalls=[];const png='data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mP8/x8AAwMCAO+jRZkAAAAASUVORK5CYII=';
function item(id,pos,state,complete=false){return {id,position:pos,fileName:'음악 '+pos+'.mp3',state,progress:state==='ready'?1:.2,error:state==='failed'?'테스트 다운로드 실패':'',metadata:{title:'음악 '+pos,artist:complete?'가수':'',album:complete?'앨범':'',albumArtist:complete?'가수':'',sourceUrl:'https://youtu.be/abcdefghijk',year:complete?2026:null,trackNumber:complete?pos:null,description:'',durationMs:60000},cover:complete?png:null};}
window.__blocks=[{id:'b0',title:'첫 재생목록',state:'open',error:'',items:[item('d0',1,'ready',true),item('d1',2,'ready'),item('d2',3,'failed')]},{id:'b1',title:'다음 단일 곡',state:'open',error:'',items:[item('d3',1,'ready')]}];
window.__dlItem=id=>window.__blocks.flatMap(b=>b.items).find(i=>i.id===id.replace('draft:',''));
function missing(i){return ['title','artist','sourceUrl','album','albumArtist','year','trackNumber'].filter(f=>!i.metadata[f]).length+(!i.cover?1:0);}
function list(){return window.__blocks.map(b=>({...b,total:b.items.length,downloaded:b.items.filter(i=>['ready','moving','imported'].includes(i.state)).length,failed:b.items.filter(i=>i.state==='failed').length,remaining:b.items.filter(i=>i.state!=='imported').length,missing:b.items.filter(i=>missing(i)>0).length,items:b.items.map(i=>({...i,missing:missing(i)}))}));}
function detail(id){const i=window.__dlItem(id);return {track:{id:i.id,path:'C:/QA/'+i.id+'.mp3',fileName:i.fileName,metadata:{...i.metadata,artists:i.metadata.artist.split(';').filter(Boolean),albumArtists:i.metadata.albumArtist.split(';').filter(Boolean)},conflict:false,readError:null},cover:i.cover,size:1000,bitrate:256,tags:'',relations:'',related:[]};}
const downloadCall=window.__TAURI_INTERNALS__.invoke;
window.__TAURI_INTERNALS__.invoke=async(cmd,args={})=>{if(cmd.startsWith('download_')||cmd==='library_trash')window.__dlCalls.push({cmd,args});
 if(cmd==='download_list')return structuredClone(list());
 if(cmd==='download_add'){window.__blocks.push({id:'b'+window.__blocks.length,title:'추가한 단일 곡',state:'open',error:'',items:[item('new',1,'queued')]});return 'new-block';}
 if(cmd==='download_editor_detail')return detail(args.id);
 if(cmd==='download_editor_save'){const i=window.__dlItem(args.edit.id),e=args.edit;if(e.field==='cover')i.cover=e.value;else if(e.field==='fileName')i.fileName=e.value+'.mp3';else i.metadata[e.field]=e.value;return detail(i.id);}
 if(cmd==='download_editor_suggestions')return [['가수',3]];
 if(cmd==='download_editor_bulk_prepare')return args.ids.map(id=>{const i=window.__dlItem(id);return {id,values:{...i.metadata,cover:null},coverPreview:null};});
 if(cmd==='download_editor_bulk_apply'){for(const row of args.rows)Object.assign(window.__dlItem(row.id).metadata,args.values);return {completed:args.rows.map(r=>r.id),failed:[]};}
 if(cmd==='download_retry'){const i=window.__dlItem(args.id);i.state='downloading';i.progress=.1;i.error='';return;}
 if(cmd==='download_remove'){if(args.blockId)window.__blocks.shift();else window.__blocks[0].items=window.__blocks[0].items.filter(i=>!args.ids.includes(i.id));return;}
 if(cmd==='download_import'){const b=window.__blocks[0];if(b.items.some(i=>i.state!=='ready'))throw new Error('다운로드 실패 항목을 먼저 처리해 주세요.');const n=b.items.filter(i=>missing(i)).length;if(n&&!args.allowMissing)return {done:0,total:b.items.length,missing:n,error:''};window.__blocks.shift();return {done:b.items.length,total:b.items.length,missing:0,error:''};}
 if(cmd==='download_settings')return {bitrate:args.bitrate??256,ytDlp:'C:/Tools/yt-dlp.exe',ffmpeg:'C:/Tools/ffmpeg.exe'};
 if(cmd==='player_track'&&args.id.startsWith('draft:'))return {...detail(args.id).track,id:args.id};
 if(cmd==='player_cover'&&args.id.startsWith('draft:'))return window.__dlItem(args.id).cover;
 if(cmd==='library_trash'){window.__tracks=window.__tracks.filter(t=>!args.ids.includes(t.id));return args.ids.length;}
 return downloadCall(cmd,args);
};
"""
with sync_playwright()as p:
 b=p.chromium.launch(headless=True);ctx=b.new_context(viewport={'width':808,'height':808});errors=[]
 def serve(route):
  path=urlparse(route.request.url).path
  if path=='/test.wav':
   headers={'Accept-Ranges':'bytes'};requested=route.request.headers.get('range','')
   if requested:
    start,end=requested.removeprefix('bytes=').split('-');start=int(start or 0);end=min(len(WAV)-1,int(end)if end else len(WAV)-1);headers['Content-Range']=f'bytes {start}-{end}/{len(WAV)}';route.fulfill(status=206,body=WAV[start:end+1],headers=headers,content_type='audio/wav')
   else:route.fulfill(body=WAV,headers=headers,content_type='audio/wav')
   return
  f=(ROOT/'dist'/(path.lstrip('/')or'index.html')).resolve()
  if not f.is_relative_to((ROOT/'dist').resolve())or not f.is_file():route.fulfill(status=404);return
  route.fulfill(body=f.read_bytes(),content_type='text/javascript'if f.suffix=='.js'else mimetypes.guess_type(f)[0]or'application/octet-stream')
 ctx.route('**/*',serve);page=ctx.new_page();page.on('pageerror',lambda e:errors.append(str(e)));page.add_init_script(MOCK+EXTRA+INIT+ENTITIES+DOWNLOADS);page.goto('https://hutch.test/');page.set_default_timeout(6000);nav=page.get_by_role('navigation',name='주 탐색');nav.get_by_role('button',name='다운로드').click();view=page.get_by_role('region',name='다운로드',exact=True);panel=view.locator('.inline-editor');expect(panel).to_be_focused();expect(panel.locator('input')).to_have_count(0);expect(panel).to_contain_text('음악 1.mp3');expect(panel.locator('nav button')).to_have_count(1);expect(view.locator('[data-download-id]')).to_have_count(3);expect(page.locator('.status')).to_contain_text('2블록 · 4곡');page.screenshot(path=str(OUT/'download-first-block.png'));expect(view.locator('[data-download-id="d0"]')).to_contain_text('입력 완료');expect(view.locator('[data-download-id="d1"]')).to_contain_text('미입력')
 assert not view.locator('.overall').count();assert not view.locator('.block-summary').count();assert not view.locator('[data-download-id="d3"]').count();expect(view.get_by_role('button',name='블록 삭제',exact=True)).to_be_visible()
 # 기존 단일·다중 편집과 진행 갱신 중 초안 유지.
 view.locator('[data-download-id="d1"]').click();view.locator('[data-download-id="d2"]').click(modifiers=['Control']);expect(panel).to_contain_text('다중 메타데이터 편집 · 2곡');panel.locator('.field').filter(has=page.locator('span',has_text='아티스트')).first.locator('.value').click();panel.get_by_role('textbox',name='아티스트',exact=True).fill('임시 작가');page.keyboard.press('Enter');expect(panel.get_by_role('button',name='적용',exact=True)).to_be_enabled();page.evaluate("window.__dispatch('hutch-downloads-changed',null)");page.wait_for_timeout(350);expect(panel).to_contain_text('임시 작가');page.get_by_role('button',name='환경설정',exact=True).click();expect(view).to_be_visible();expect(panel).to_contain_text('임시 작가');panel.get_by_role('button',name='적용',exact=True).click();page.wait_for_function("window.__dlItem('d1').metadata.artist==='임시 작가'")
 view.locator('[data-download-id="d2"]').get_by_role('button',name='재시도',exact=True).click();expect(view.locator('[data-download-id="d2"]')).to_contain_text('다운로드');page.evaluate("window.__dlItem('d2').state='ready';window.__dlItem('d2').progress=1;window.__dispatch('hutch-downloads-changed',null)");expect(view.locator('[data-download-id="d2"]')).to_contain_text('미입력');assert view.locator('td.number').all_text_contents()==['1','2','3']
 view.locator('[data-download-id="d0"]').dblclick();expect(page.get_by_role('button',name='미리듣기 종료',exact=True)).to_be_visible();expect(page.locator('.player-bar')).to_contain_text('미리듣기');page.get_by_role('button',name='미리듣기 종료',exact=True).click();expect(page.get_by_role('button',name='미리듣기 종료',exact=True)).to_have_count(0)
 # 삭제는 확인 전에는 호출되지 않고, 취소 후 편집기로 돌아간다.
 view.locator('[data-download-id="d2"]').click(button='right');page.get_by_role('menuitem',name='삭제',exact=True).click();dialog=page.get_by_role('dialog');expect(dialog).to_be_visible();assert not any(c['cmd']=='download_remove'for c in page.evaluate('window.__dlCalls'));dialog.get_by_role('button',name='취소',exact=True).click();expect(dialog).to_have_count(0)
 page.screenshot(path=str(OUT/'download-block-review.png'));view.get_by_role('button',name='라이브러리로 이동',exact=True).click();expect(page.get_by_role('dialog',name='미입력 항목 포함')).to_be_visible();page.keyboard.press('Escape');expect(page.get_by_role('dialog')).to_have_count(0);view.get_by_role('button',name='라이브러리로 이동',exact=True).click();page.get_by_role('dialog').get_by_role('button',name='확인',exact=True).click();expect(view.locator('[data-download-id]')).to_have_count(1);expect(panel).to_contain_text('음악 1.mp3');expect(view.locator('.current')).to_contain_text('다음 단일 곡')
 # URL 입력은 실제 대기열 추가 명령을 실행한다.
 page.keyboard.press('Control+f');page.get_by_role('textbox',name='검색 또는 URL 입력').fill('https://youtu.be/X3Nob_3LHTA');page.keyboard.press('Enter');page.wait_for_function("window.__dlCalls.some(c=>c.cmd==='download_add'&&c.args.mode==='single')");expect(page.locator('.status')).to_contain_text('2블록')
 # 로컬 파일 삭제 역시 확인 후에만 휴지통 명령을 호출한다.
 nav.get_by_role('button',name='로컬 파일',exact=True).click();rows=page.locator('.files tr[data-track-id]');rows.first.click();rows.first.focus();page.keyboard.press('Delete');expect(page.get_by_role('dialog',name='로컬 파일 삭제')).to_be_visible();page.get_by_role('dialog').get_by_role('button',name='확인',exact=True).click();expect(rows).to_have_count(2);assert any(c['cmd']=='library_trash'for c in page.evaluate('window.__dlCalls'));page.evaluate("window.__blocks=[{id:'large',title:'큰 재생목록',state:'open',error:'',items:Array.from({length:1000},(_,i)=>({...window.__dlItem('d3'),id:'large'+i,position:i+1,state:'ready'}))}];window.__dispatch('hutch-downloads-changed',null)");nav.get_by_role('button',name='다운로드').click();expect(view.locator('[data-download-id]')).to_have_count(200);view.locator('.download-scroll').evaluate('(e)=>e.scrollTop=12000');page.wait_for_timeout(100);expect(view.locator('[data-download-id="large500"]')).to_be_attached();assert view.locator('[data-download-id]').count()<=200;assert not errors,errors;assert page.evaluate('document.documentElement.scrollWidth<=innerWidth');print('PASS: 블록 현황·첫 곡 편집·다중 초안 유지·순서/재시도·미리듣기 복귀·삭제 확인·미입력 확인/일괄 편입·다음 블록·URL 추가·로컬 휴지통');b.close()
