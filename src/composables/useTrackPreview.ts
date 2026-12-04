/** 큐를 다시 열 때 같은 커버를 재독하지 않는다. 캐시는 개수와 문자열 용량을 제한한다. */
import {watch} from 'vue';
import {invoke} from '@tauri-apps/api/core';
import {libraryRevision,type Track} from './useLibrary';
const covers=new Map<string,string|null>(),tracks=new Map<string,Track>(),pendingCover=new Map<string,Promise<string|null>>(),pendingTrack=new Map<string,Promise<Track>>();
let bytes=0,generation=0;
function touch<T>(map:Map<string,T>,id:string){const value=map.get(id)!;map.delete(id);map.set(id,value);return value;}
export function readCover(id:string):Promise<string|null>{if(covers.has(id))return Promise.resolve(touch(covers,id));if(pendingCover.has(id))return pendingCover.get(id)!;const version=generation;const task=invoke<string|null>('player_cover',{id}).then(value=>{if(version===generation){const size=(value?.length??0)*2;if(size<=8*1024*1024){covers.set(id,value);bytes+=size;while(covers.size>64||bytes>8*1024*1024){const key=covers.keys().next().value!;bytes-=(covers.get(key)?.length??0)*2;covers.delete(key);}}}return value;}).finally(()=>{if(pendingCover.get(id)===task)pendingCover.delete(id);});pendingCover.set(id,task);return task;}
export function readPreviewTrack(id:string):Promise<Track>{if(tracks.has(id))return Promise.resolve(touch(tracks,id));if(pendingTrack.has(id))return pendingTrack.get(id)!;const version=generation;const task=invoke<Track>('player_track',{id}).then(track=>{if(version===generation){tracks.set(id,track);if(tracks.size>64)tracks.delete(tracks.keys().next().value!);}return track;}).finally(()=>{if(pendingTrack.get(id)===task)pendingTrack.delete(id);});pendingTrack.set(id,task);return task;}
const stop=watch(libraryRevision,()=>{generation++;covers.clear();tracks.clear();pendingCover.clear();pendingTrack.clear();bytes=0;});
if(import.meta.hot)import.meta.hot.dispose(stop);
