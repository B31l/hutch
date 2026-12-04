/** 입력 저장을 기다린 뒤 사용자 동작을 재개한다. 파일 쓰기는 기존 안전 저장 명령에 위임한다. */
type Editor={busy:()=>boolean;finish:()=>Promise<boolean>;cancel:()=>void};
let editor:Editor|null=null;const passed=new WeakSet<Event>();let actions=Promise.resolve();
export function registerEditGate(value:Editor){editor=value;return()=>{if(editor===value)editor=null;};}
export async function prepareEditAction(rollback=false){const current=editor;if(!current)return true;if(await current.finish())return true;if(rollback){current.cancel();return true;}return false;}
export function installEditActionGate(){
 const handle=(event:Event)=>{if(passed.has(event)||!editor?.busy())return;const target=event.target as HTMLElement;if(!target?.closest)return;
 if(target.closest('.suggestions,[role="menu"],.confirm'))return;
 if(event instanceof KeyboardEvent){if(event.isComposing||!(event.ctrlKey&&event.key.toLowerCase()==='f'||event.altKey&&['1','2'].includes(event.key)))return;}
 else if(target.closest('.editing'))return;
 const play=event.type==='dblclick'&&!!target.closest('[data-track-id],.queue-scroll')||!!target.closest('[data-play-action]');
 const fallback=target.closest<HTMLElement>('button,[data-track-id],.inline-editor,.command');event.preventDefault();event.stopImmediatePropagation();
 actions=actions.then(async()=>{if(!await prepareEditAction(play))return;const node=target.isConnected?target:fallback;if(!node?.isConnected)return;const next=event instanceof KeyboardEvent?new KeyboardEvent(event.type,event):new MouseEvent(event.type,event as MouseEvent);passed.add(next);if(node.matches('input,textarea'))node.focus();node.dispatchEvent(next);}).catch(()=>{});
 };
 for(const type of ['click','dblclick','contextmenu','keydown'])window.addEventListener(type,handle,true);
 return()=>{for(const type of ['click','dblclick','contextmenu','keydown'])window.removeEventListener(type,handle,true);};
}
