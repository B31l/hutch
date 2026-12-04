/** 다운로드 현황은 어느 페이지에서든 구독한다. 잦은 진행 이벤트는 묶어서 조회한다. */
import {computed,shallowRef} from 'vue';
import {invoke,isTauri} from '@tauri-apps/api/core';
import {listen} from '@tauri-apps/api/event';
import type {Metadata} from './useLibrary';
export type DownloadItem={id:string;position:number;fileName:string;state:string;progress:number;error:string;missing:number;metadata:Metadata};
export type DownloadBlock={id:string;title:string;state:string;error:string;total:number;downloaded:number;failed:number;remaining:number;missing:number;items:DownloadItem[]};
export const downloadBlocks=shallowRef<DownloadBlock[]>([]);
export const downloadFocus=shallowRef('');
// 편입 진행은 툴바를 밀어내지 않고 하단 공통 상태줄에서 표시한다.
export const downloadImportProgress=shallowRef<{blockId:string;done:number;total:number}|null>(null);
export const downloadTotals=computed(()=>downloadBlocks.value.reduce((s,b)=>({blocks:s.blocks+1,total:s.total+b.total,done:s.done+b.downloaded,failed:s.failed+b.failed}),{blocks:0,total:0,done:0,failed:0}));
let sequence=0;
export async function refreshDownloads(){const token=++sequence;const rows=await invoke<DownloadBlock[]>('download_list');if(token===sequence)downloadBlocks.value=rows??[];}
export async function initializeDownloads(){if(!isTauri())return ()=>{};let disposed=false,timer:ReturnType<typeof setTimeout>|undefined;const stop=await listen('hutch-downloads-changed',()=>{if(!timer)timer=setTimeout(()=>{timer=undefined;if(!disposed)void refreshDownloads().catch(()=>{});},180);});try{await refreshDownloads();}catch(e){stop();throw e;}return ()=>{disposed=true;++sequence;stop();clearTimeout(timer);};}
