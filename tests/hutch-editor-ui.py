"""임시 명령 응답으로 외부 편집 화면의 배치·키보드·저장·복구 동작을 검사한다."""

from pathlib import Path

from urllib.parse import urlparse

import ast,mimetypes,json,time

from playwright.sync_api import sync_playwright,expect

ROOT=Path(__file__).resolve().parents[1];OUT=Path(__file__).parent/'hutch-editor-qa';OUT.mkdir(exist_ok=True)

module=ast.parse((Path(__file__).parent/'hutch-integrations-ui.py').read_text(encoding='utf8'))

MOCK=next(ast.literal_eval(n.value) for n in module.body if isinstance(n,ast.Assign) and any(isinstance(x,ast.Name) and x.id=='MOCK' for x in n.targets))

EXTRA=r'''

window.__detail={track:{...window.__tracks[0],fileName:'Artist - Test.mp3',metadata:{...window.__tracks[0].metadata,sourceUrl:'',title:'Test',artist:'Artist'}},cover:null,size:12345,bitrate:192,tags:'',relations:''};window.__history=[];

const baseInvoke=window.__TAURI_INTERNALS__.invoke;

window.__TAURI_INTERNALS__.invoke=async(cmd,args={})=>{

 if(!cmd.startsWith('editor_'))return baseInvoke(cmd,args);window.__calls.push({cmd,args});

 if(cmd==='editor_selection')return 'file0';

 if(cmd==='editor_detail')return structuredClone(window.__detail);

 if(cmd==='editor_history')return structuredClone(window.__history);

 if(cmd==='editor_suggestions')return [['Artist Alpha',50],['Artist Beta',2]];

 if(cmd==='editor_recent')return args.field==='sourceUrl'?null:args.field==='trackNumber'?5:'Recent Artist';

 if(cmd==='editor_save'){

  const e=args.edit;if(e.value==='FAIL')throw Error('저장 실패 테스트');

  window.__history.unshift({id:'change'+window.__history.length,commitId:e.commitId,created:Date.now(),direction:'HUTCH → FS',state:'완료',error:'',before:{[e.field]:e.expected},after:{[e.field]:e.value}});

  if(e.field==='fileName')window.__detail.track.fileName=e.value+'.mp3';else if(['tags','relations','cover'].includes(e.field))window.__detail[e.field]=e.value;else window.__detail.track.metadata[e.field]=e.value;return structuredClone(window.__detail);

 }

 if(cmd==='editor_restore'){const c=window.__history.find(v=>v.id===args.changeId);window.__detail.track.metadata[args.field]=c.before[args.field];return structuredClone(window.__detail);}

 return null;

};

'''

with sync_playwright() as p:

 browser=p.chromium.launch(headless=True);ctx=browser.new_context(viewport={'width':360,'height':650});errors=[]

 def serve(route):

  url=urlparse(route.request.url);file=(ROOT/'dist'/(url.path.lstrip('/') or 'index.html')).resolve()

  if not file.is_relative_to((ROOT/'dist').resolve()) or not file.is_file():route.fulfill(status=404);return

  route.fulfill(body=file.read_bytes(),content_type='text/javascript' if file.suffix=='.js' else mimetypes.guess_type(file)[0] or 'application/octet-stream')

 ctx.route('**/*',serve);page=ctx.new_page();page.set_default_timeout(5000);print('browser ready',flush=True);page.on('pageerror',lambda e:errors.append(str(e)));page.add_init_script(MOCK+EXTRA)

 start=time.perf_counter();page.goto('https://hutch.test/?editor=1');expect(page.locator('header strong')).to_have_text('Artist - Test');ready=(time.perf_counter()-start)*1000;print('editor loaded',flush=True)

 print('edit test',flush=True);title=page.locator('.field').filter(has=page.locator('span',has_text='제목')).first

 before=title.locator('.value').bounding_box();title.locator('.value').click();textbox=page.get_by_role('textbox',name='제목',exact=True);expect(textbox).to_be_focused();during=textbox.bounding_box();assert before['y']==during['y'] and before['height']==during['height'],(before,during)

 textbox.fill('Updated');textbox.press('Enter');expect(title).to_contain_text('Updated')

 artist=page.locator('.field').filter(has=page.locator('span',has_text='아티스트')).first;artist.locator('.value').click();expect(page.locator('.suggestions')).to_have_count(0)

 box=page.get_by_role('textbox',name='아티스트',exact=True);box.fill('Art');expect(page.locator('.suggestions li')).to_have_count(2);box.press('ArrowDown');box.press('Enter');expect(box).to_have_value('Artist Alpha');box.press('Enter');expect(artist).to_contain_text('Artist Alpha')

 artist.locator('.value').click(button='right');expect(artist).to_contain_text('Artist Alpha') # 빈 항목만 허용

 source=page.locator('.field').filter(has=page.locator('span',has_text='원본 링크')).first;source.locator('.value').click(button='right');assert not any(c['cmd']=='editor_recent' and c['args']['field']=='sourceUrl' for c in page.evaluate('window.__calls'))

 title.locator('.value').click();box=page.get_by_role('textbox',name='제목',exact=True);box.fill('Canceled');box.press('Escape');expect(title).to_contain_text('Updated')

 title.locator('.value').click();box=page.get_by_role('textbox',name='제목',exact=True);box.fill('FAIL');box.press('Enter');expect(page.locator('footer')).to_contain_text('저장 실패');expect(box).to_have_value('FAIL');box.press('Escape')

 fn=page.locator('.field').filter(has=page.locator('span',has_text='파일명')).first;fn.locator('.value').click();expect(page.get_by_role('textbox',name='파일명')).to_have_value('Artist - Test');page.keyboard.press('Escape')

 page.get_by_role('button',name='사용자 정의',exact=True).click();page.locator('.field').first.locator('.value').click();page.get_by_role('textbox',name='태그').fill('게임;수집');page.keyboard.press('Enter');expect(page.locator('.field').first).to_contain_text('게임;수집')

 page.get_by_role('button',name='이력',exact=True).click();expect(page.locator('.change')).to_have_count(3);page.screenshot(path=str(OUT/'history.png'))

 page.get_by_role('button',name='ID3',exact=True).click();page.screenshot(path=str(OUT/'editor.png'));assert page.evaluate('document.documentElement.scrollWidth===innerWidth')

 assert page.locator('main').evaluate('(e)=>e.scrollHeight<=e.clientHeight'), '기본 편집창 스크롤 발생'

 # 1800개 목록에서 선택→편집 명령까지 응답 시간을 측정한다(네이티브 창 생성 시간 제외).

 main=ctx.new_page();main.add_init_script(MOCK+EXTRA+"window.__status.root='C:/QA';window.__status.total=1800;window.__tracks=Array.from({length:1800},(_,i)=>({...window.__tracks[0],id:'file'+i}));")

 main.goto('https://hutch.test/');expect(main.locator('tbody tr')).to_have_count(200);t=time.perf_counter();main.locator('tbody tr').first.focus();main.keyboard.press('F2');expect(main.locator('.inline-editor')).to_be_visible();dispatch=(time.perf_counter()-t)*1000

 assert not errors,errors

 result={'editorReadyMs':round(ready,1),'listToEditorCommandMs':round(dispatch,1),'renderedRows':200,'totalRows':1800,'inputHeight':during['height'],'layoutShiftPx':during['y']-before['y']}

 (OUT/'results.json').write_text(json.dumps(result,indent=2),encoding='utf8');print('PASS: 편집·키보드 자동완성·저장 실패 유지·파일명 확장자 제외·사용자 정의·이력·배치 검사',result);browser.close()

