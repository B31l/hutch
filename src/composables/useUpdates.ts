/** 릴리스 확인은 백그라운드에서, 설치는 사용자의 클릭으로만 시작한다. */
import {computed,ref} from 'vue';
import {invoke,isTauri} from '@tauri-apps/api/core';
import {listen} from '@tauri-apps/api/event';
import {showConnections} from './useWorkspace';
import {prepareEditAction} from '../services/editActionGate';
export interface UpdateStatus{current:string;latest:string|null;lts:string|null;notes:string;phase:string;downloaded:number;total:number|null;error:string|null;enabled:boolean}
export const update=ref<UpdateStatus>({current:'',latest:null,lts:null,notes:'',phase:'idle',downloaded:0,total:null,error:null,enabled:false});
export const updating=computed(()=>['downloading','preparing'].includes(update.value.phase));
export const updateLabel=computed(()=>update.value.phase==='downloading'?'다운로드'+(update.value.total?' '+Math.min(100,Math.floor(update.value.downloaded/update.value.total*100))+'%':' 중'):update.value.phase==='preparing'?'설치 준비 중':'업데이트');
export async function initializeUpdates(){if(!isTauri())return()=>{};const stop=await listen<UpdateStatus>('hutch-update-state',e=>update.value=e.payload);try{update.value=await invoke('update_status');}catch{stop();}return stop;}
export async function checkUpdates(){if(!isTauri()||updating.value)return;try{update.value=await invoke('update_check');}catch(e){update.value={...update.value,phase:'error',error:String(e)};}}
export async function installUpdate(){if(!isTauri()||updating.value||!await prepareEditAction())return;try{await invoke('update_install');}catch(e){update.value={...update.value,phase:'error',error:String(e)};showConnections('updates');}}
