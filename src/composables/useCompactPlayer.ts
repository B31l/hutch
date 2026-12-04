/** 같은 창의 접기·펼치기 상태와 여백 드래그. 재생 컴포넌트는 재마운트하지 않는다. */
import {ref} from 'vue';
import {invoke} from '@tauri-apps/api/core';
import {listen} from '@tauri-apps/api/event';
import {notify} from './useNotifications';
export const compactPlayer=ref(false),compactAbove=ref(true),compactTop=ref(720),compactSpace=ref(720);
let cleanupPanels=()=>{},requests=Promise.resolve(),frame=0,origin:{x:number;y:number;cx:number;cy:number;moving:boolean}|null=null,delta={dx:0,dy:0};
function draggable(target:EventTarget|null){return target instanceof Element&&!target.closest('button,input,.track-info,.queue,.volume,.volume-menu,.seek-wrap,.time');}
export function compactDown(event:PointerEvent){if(!compactPlayer.value||event.button!==0||!draggable(event.target))return;origin={x:event.screenX,y:event.screenY,cx:event.clientX,cy:event.clientY,moving:false};(event.currentTarget as HTMLElement).setPointerCapture(event.pointerId);}
export function compactDouble(event:MouseEvent){if(compactPlayer.value&&draggable(event.target))void invoke('player_window_restore').catch(e=>notify(String(e),'error'));}
export function compactPanel(height:number,left?:number,width?:number){if(!compactPlayer.value)return;requests=requests.then(async()=>{try{const result=await invoke<{above:boolean;height:number}>('player_window_panel',{height,left:left??null,width:width??null});if(result){compactAbove.value=result.above;compactSpace.value=result.height;}}catch(e){notify(String(e),'error');}});}
function send(dx:number,dy:number,finish:boolean){requests=requests.then(async()=>{try{await invoke('player_window_drag',{dx,dy,finish});}catch(e){notify(String(e),'error');}});}
function moved(event:PointerEvent){if(!origin)return;if(!(event.buttons&1)){up(event);return;}if(!origin.moving){if(Math.hypot(event.clientX-origin.cx,event.clientY-origin.cy)<4)return;origin.moving=true;cleanupPanels();compactPanel(0);}delta={dx:event.screenX-origin.x,dy:event.screenY-origin.y};if(!frame)frame=requestAnimationFrame(()=>{frame=0;send(delta.dx,delta.dy,false);});}
function up(event:PointerEvent){if(!origin)return;cancelAnimationFrame(frame);frame=0;if(origin.moving)send(event.screenX-origin.x,event.screenY-origin.y,true);origin=null;}
export async function initializeCompactPlayer(closePanels:()=>void){cleanupPanels=closePanels;const stop=await listen<{compact:boolean;above:boolean;top:number}>('hutch-compact-layout',event=>{cleanupPanels();compactPlayer.value=event.payload.compact;compactAbove.value=event.payload.above;compactTop.value=event.payload.top;compactSpace.value=event.payload.above?event.payload.top:Math.max(0,innerHeight-event.payload.top-64);});document.addEventListener('pointermove',moved);document.addEventListener('pointerup',up);document.addEventListener('pointercancel',up);return()=>{stop();cancelAnimationFrame(frame);document.removeEventListener('pointermove',moved);document.removeEventListener('pointerup',up);document.removeEventListener('pointercancel',up);};}
