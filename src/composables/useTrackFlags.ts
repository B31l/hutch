/** 좋아요와 최근 재생은 음원 태그와 분리해 DB에 저장한다. */
import {ref} from 'vue';
import {invoke,isTauri} from '@tauri-apps/api/core';
import {listen} from '@tauri-apps/api/event';
export const likedIds=ref(new Set<string>()),flagsRevision=ref(0),recentRevision=ref(0);
async function refresh(){likedIds.value=new Set(await invoke<string[]>('library_likes'));flagsRevision.value++;}
export async function initializeFlags(){if(!isTauri())return()=>{};const stop=await listen<{kind:string;id:string;liked?:boolean}|null>('hutch-flags-changed',event=>{const value=event.payload;if(value?.kind==='play'){recentRevision.value++;}else if(value?.kind==='like'){const ids=new Set(likedIds.value);if(value.liked)ids.add(value.id);else ids.delete(value.id);likedIds.value=ids;flagsRevision.value++;}else void refresh().catch(()=>{});});try{await refresh();return stop;}catch(e){stop();throw e;}}
export async function toggleLike(id:string){await invoke('library_set_liked',{id,liked:!likedIds.value.has(id)});}
export async function recordPlay(id:string){if(isTauri())await invoke('library_record_play',{id});}
