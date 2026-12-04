"""복구 검토·취소·개별 복구·충돌 기본값·실패 UX를 가상 데이터로 검증한다."""
from pathlib import Path
import ast,mimetypes
from urllib.parse import urlparse
from playwright.sync_api import sync_playwright,expect
ROOT=Path('C:/WorkSpace/hutch');OUT=ROOT/'tests/hutch-docked-qa'
def const(file,name):
 tree=ast.parse((ROOT/'tests'/file).read_text(encoding='utf8'));return next(ast.literal_eval(n.value)for n in tree.body if isinstance(n,ast.Assign)and any(isinstance(x,ast.Name)and x.id==name for x in n.targets))
MOCK=const('hutch-integrations-ui.py','MOCK');EXTRA=const('hutch-editor-ui.py','EXTRA');INIT=const('hutch-inline-ui.py','INIT');HISTORY=const('hutch-history-shell-ui.py','HISTORY')
ACTIONS=r"""
const actionsCall=window.__TAURI_INTERNALS__.invoke;window.__actions=[];window.__fail=false;window.__applied=false;window.__delay=false;
window.__TAURI_INTERNALS__.invoke=async(cmd,args={})=>{
 if(cmd==='history_changes')return [{id:'change',trackId:'file0',fileName:'Example.mp3',before:{artist:'Old artist'},after:{artist:'New artist'},state:'완료',error:''},{id:'second',trackId:'file1',fileName:'Second.mp3',before:{album:'Old album'},after:{album:'New album'},state:'완료',error:''}];
 if(cmd==='history_prepare_restore'||cmd==='history_prepare_conflict'){window.__actions.push({cmd,args});return {token:'review-token',rows:[{trackId:'file0',fileName:'Example.mp3',before:{artist:'New artist'},after:{artist:'Old artist'}}]};}
 if(cmd==='history_apply'){window.__actions.push({cmd,args});if(window.__fail)throw new Error('검토 후 파일 또는 DB가 변경되었습니다.');if(window.__delay)await new Promise(resolve=>window.__finishApply=resolve);window.__applied=true;return {commitId:'restore',done:1,total:1,error:''};}
 if(cmd==='history_conflicts'&&window.__applied)return [];
 return actionsCall(cmd,args);
};
"""
with sync_playwright()as p:
 b=p.chromium.launch(headless=True);ctx=b.new_context(viewport={'width':808,'height':808});errors=[]
 def serve(route):
  f=(ROOT/'dist'/(urlparse(route.request.url).path.lstrip('/')or'index.html')).resolve()
  if not f.is_relative_to((ROOT/'dist').resolve())or not f.is_file():route.fulfill(status=404);return
  route.fulfill(body=f.read_bytes(),content_type='text/javascript'if f.suffix=='.js'else mimetypes.guess_type(f)[0]or'application/octet-stream')
 ctx.route('**/*',serve);page=ctx.new_page();page.on('pageerror',lambda e:errors.append(str(e)));page.add_init_script(MOCK+EXTRA+INIT+HISTORY+ACTIONS);page.goto('https://hutch.test/');page.set_default_timeout(5000)
 page.get_by_role('navigation',name='주 탐색').get_by_role('button',name='이력',exact=True).click();view=page.get_by_role('region',name='편집 이력');expect(view.get_by_role('button',name='작업 복구',exact=True)).to_be_enabled();expect(view.get_by_role('complementary',name='변경 파일 목록').locator('button')).to_have_count(2);view.get_by_role('complementary',name='변경 파일 목록').get_by_role('button',name='Second.mp3 1건 변경').click();expect(view.locator('main')).to_contain_text('Old album');expect(view.locator('main')).not_to_contain_text('Old artist');page.keyboard.press('ArrowUp');expect(view.locator('main')).to_contain_text('Old artist');page.screenshot(path=str(OUT/'history-three-columns.png'));view.get_by_role('button',name='작업 복구',exact=True).click();dialog=page.get_by_role('dialog',name='변경 적용 확인');expect(dialog).to_be_visible();expect(dialog).to_contain_text('Old artist');expect(dialog).to_contain_text('New artist');box=dialog.bounding_box();assert abs(box['x']+box['width']/2-404)<1;assert box['height']<700
 dialog.get_by_role('button',name='취소',exact=True).click();expect(dialog).to_have_count(0);assert not page.evaluate('window.__applied')
 view.get_by_role('button',name='아티스트 복구',exact=True).click();expect(dialog).to_be_visible();assert page.evaluate('window.__actions.at(-1).args.field')=='artist';page.keyboard.press('Escape');expect(dialog).to_have_count(0)
 view.get_by_role('button',name='곡 복구',exact=True).click();assert page.evaluate('window.__actions.at(-1).args.trackId')=='file0';page.evaluate('window.__delay=true');dialog.get_by_role('button',name='확인',exact=True).click();expect(dialog.get_by_role('button',name='취소',exact=True)).to_be_disabled();expect(dialog.locator('progress')).to_be_visible();page.evaluate('window.__finishApply();window.__delay=false');expect(dialog).to_have_count(0);assert page.evaluate('window.__actions.at(-1).cmd')=='history_apply';assert page.evaluate('window.__applied')
 page.evaluate('window.__applied=false');view.get_by_role('button',name='미해결 충돌',exact=True).click();expect(view.get_by_role('radio',name='제목 파일값 사용')).to_be_checked();expect(view.get_by_role('radio',name='제목 HUTCH 값 사용')).not_to_be_checked();view.get_by_role('radio',name='제목 HUTCH 값 사용').check();view.get_by_role('button',name='적용 검토',exact=True).click();expect(dialog).to_be_visible();assert page.evaluate('window.__actions.at(-1).args.choices.title')=='db';dialog.get_by_role('button',name='취소',exact=True).click();view.get_by_role('button',name='파일값 전체 선택',exact=True).click();expect(view.get_by_role('radio',name='제목 파일값 사용')).to_be_checked();page.screenshot(path=str(OUT/'history-conflict-review.png'))
 view.get_by_role('button',name='적용 검토',exact=True).click();page.evaluate('window.__fail=true');dialog.get_by_role('button',name='확인',exact=True).click();expect(dialog).to_have_count(0);expect(view.get_by_role('radio',name='제목 파일값 사용')).to_be_checked();assert not errors,errors;assert page.evaluate('document.documentElement.scrollWidth<=innerWidth');print('PASS: 커밋/곡/필드 복구·검토 후 취소/확인·중앙 배치·파일 우선/필드별 선택·외부 변경 오류·가로 넘침 없음');b.close()
