/** 화면과 독립된 단일 로컬 재생 엔진. 마지막 곡·위치·음량·큐를 복원하되 자동 재생하지 않는다. */
import {ref,shallowRef,computed,watch} from 'vue';
import {invoke,isTauri} from '@tauri-apps/api/core';
import {libraryRevision,type Track} from './useLibrary';
import {localMediaUrl} from '../backend/localFiles';
import {libraryView} from './useWorkspace';
import {readCover} from './useTrackPreview';
import {recordPlay} from './useTrackFlags';
import {compactPlayer} from './useCompactPlayer';
import {requestTrackFocus,requestInlineEdit} from './useInlineEdit';
import {activePage} from './useWorkspace';
import {downloadFocus} from './useDownloads';
import {notify} from './useNotifications';
export type QueueSource={kind:'album'|'artist';key:string};
type Saved={source?:QueueSource|null;id:string;position:number;volume:number;muted:boolean;repeat:'off'|'all'|'one';shuffle:boolean;queue:string[];originalQueue?:string[];info?:Track};
const key='hutch-player-v1',queueKey='hutch-player-queue-v1';
function read():Partial<Saved>{function value(name:string){try{return JSON.parse(localStorage.getItem(name)??'{}');}catch{return {};}}return {...value(key),...value(queueKey)};}
const saved=read();
export const queueSource=shallowRef<QueueSource|null>(saved.source&&['album','artist'].includes(saved.source.kind)&&typeof saved.source.key==='string'?saved.source:null);
export const currentTrack=shallowRef<Track|null>(saved.info??null),isPlaying=ref(false),position=ref(Number.isFinite(saved.position)?Math.max(0,saved.position!):0),duration=ref((saved.info?.metadata.durationMs??0)/1000),volume=ref(Number.isFinite(saved.volume)?Math.min(1,Math.max(0,saved.volume!)):.7),muted=ref(saved.muted===true),repeat=ref<'all'|'one'>(saved.repeat==='one'?'one':'all'),shuffle=ref(saved.shuffle===true),queue=shallowRef<string[]>(Array.isArray(saved.queue)?saved.queue.filter(v=>typeof v==='string').slice(0,50000):[]),available=ref(false),mediaReady=ref(false),playerCover=ref('');
export const previewMode=ref(false);
let previewBackup:{track:Track|null;position:number;queue:string[];original:string[];source:QueueSource|null}|null=null;
const originalQueue=shallowRef<string[]>(Array.isArray(saved.originalQueue)?saved.originalQueue.filter(v=>typeof v==='string').slice(0,50000):[...queue.value]);
export const queueIndex=computed(()=>queue.value.indexOf(currentTrack.value?.id??''));
export const displayQueue=computed(()=>{const index=Math.max(0,queueIndex.value);return [...queue.value.slice(index),...queue.value.slice(0,index)];});
function shuffled(ids:readonly string[]){const result=[...ids];for(let i=result.length-1;i>0;i--){const j=Math.floor(Math.random()*(i+1));[result[i],result[j]]=[result[j]!,result[i]!];}return result;}
let audio:HTMLAudioElement|null=null,loadSequence=0,lastSave=0,initialized=false;
let storedQueue:readonly string[]|null=null,storedOriginal:readonly string[]|null=null;
function persist(){if(previewMode.value)return;try{if(storedQueue!==queue.value||storedOriginal!==originalQueue.value){localStorage.setItem(queueKey,JSON.stringify({queue:queue.value,originalQueue:originalQueue.value}));storedQueue=queue.value;storedOriginal=originalQueue.value;}const t=currentTrack.value;localStorage.setItem(key,JSON.stringify({id:t?.id,position:position.value,volume:volume.value,muted:muted.value,repeat:repeat.value,shuffle:shuffle.value,source:queueSource.value,info:t?{...t,metadata:{...t.metadata,description:''}}:undefined}));}catch{/* 저장 공간 부족이 재생을 중단시키지는 않는다. */}}
export function initializePlayer(){if(initialized)return;initialized=true;audio=new Audio();audio.preload='metadata';audio.volume=volume.value;audio.muted=muted.value;
 audio.addEventListener('timeupdate',()=>{position.value=audio!.currentTime;if(Date.now()-lastSave>2000){lastSave=Date.now();persist();}});
 audio.addEventListener('play',()=>{isPlaying.value=true;persist();if(currentTrack.value&&!previewMode.value)void recordPlay(currentTrack.value.id).catch(()=>{});});audio.addEventListener('pause',()=>{isPlaying.value=false;persist();});
 audio.addEventListener('durationchange',()=>{if(Number.isFinite(audio!.duration))duration.value=audio!.duration;});
 audio.addEventListener('ended',()=>{if(repeat.value==='one'){seek(0);void togglePlay();}else void advance(1,true);});
 audio.addEventListener('error',()=>{available.value=false;mediaReady.value=false;isPlaying.value=false;persist();});
 window.addEventListener('beforeunload',persist);window.addEventListener('pagehide',persist);
 if(saved.id&&isTauri())void invoke<Track>('player_track',{id:saved.id}).then(track=>{if(loadSequence===0)return load(track,false,position.value);}).catch(()=>{available.value=false;});
}
async function cover(id:string,sequence:number){try{const url=await readCover(id);if(sequence===loadSequence)playerCover.value=url??'';}catch{if(sequence===loadSequence)playerCover.value='';}}
async function load(track:Track,play:boolean,resume=0){initializePlayer();const sequence=++loadSequence;audio!.pause();mediaReady.value=false;currentTrack.value=track;playerCover.value='';duration.value=track.metadata.durationMs/1000;position.value=resume;available.value=!!track.path;
 audio!.src=localMediaUrl(track.path);audio!.addEventListener('loadedmetadata',()=>{if(sequence!==loadSequence)return;mediaReady.value=true;const end=Number.isFinite(audio!.duration)?audio!.duration:resume;audio!.currentTime=Math.max(0,Math.min(resume,end));position.value=audio!.currentTime;},{once:true});audio!.load();persist();if(isTauri())void cover(track.id,sequence);
 if(play){try{await audio!.play();}catch(error){if(sequence!==loadSequence||(error instanceof DOMException&&error.name==='AbortError'))return;isPlaying.value=false;notify(`재생 실패: ${String(error)}`,'error');}}
}
export async function playTrack(track:Track,query='',sort?:string,scopeIds?:readonly string[],source?:QueueSource){previewMode.value=false;previewBackup=null;initializePlayer();const request=++queueRequest;try{const ids=scopeIds?[...scopeIds]:isTauri()?await invoke<string[]>('player_queue',{query,kind:libraryView.value,sort}):[track.id];if(request!==queueRequest)return;queueSource.value=source??null;originalQueue.value=[...new Set(ids.includes(track.id)?ids:[track.id,...ids])];queue.value=shuffle.value?[track.id,...shuffled(originalQueue.value.filter(id=>id!==track.id))]:[...originalQueue.value];await load(track,true);}catch(error){notify(String(error),'error');}}
let queueRequest=0;
export async function togglePlay(){initializePlayer();if(!currentTrack.value)return;if(audio&&!audio.paused){audio.pause();return;}if(!available.value){try{await load(await invoke<Track>('player_track',{id:currentTrack.value.id}),true,position.value);}catch(error){notify(String(error),'error');}return;}try{await audio!.play();}catch(error){notify(String(error),'error');}}
export function pausePlayer(){audio?.pause();}
export function seek(value:number){if(!audio||!available.value||!Number.isFinite(value))return;const max=Number.isFinite(audio.duration)?audio.duration:duration.value;audio.currentTime=Math.max(0,Math.min(value,max));position.value=audio.currentTime;persist();}
export function setVolume(value:number){volume.value=Math.max(0,Math.min(1,value));if(audio)audio.volume=volume.value;if(volume.value>0){muted.value=false;if(audio)audio.muted=false;}persist();}
export function toggleMute(){muted.value=!muted.value;if(audio)audio.muted=muted.value;persist();}
export function cycleRepeat(){repeat.value=repeat.value==='one'?'all':'one';persist();}
export function toggleShuffle(){shuffle.value=!shuffle.value;const id=currentTrack.value?.id;queue.value=shuffle.value&&id?[id,...shuffled(originalQueue.value.filter(v=>v!==id))]:[...originalQueue.value];persist();}
export async function advance(step:number,_ended=false){if(!queue.value.length)return;const request=++queueRequest;const index=(queueIndex.value+step+queue.value.length)%queue.value.length;
 try{const track=await invoke<Track>('player_track',{id:queue.value[index]});if(request===queueRequest)await load(track,true);}catch(error){if(request===queueRequest){isPlaying.value=false;notify(String(error),'error');}}
}
export async function queuePreview(){const ids=displayQueue.value.slice(0,12);return(await Promise.all(ids.map(id=>invoke<Track>('player_track',{id}).catch(()=>null)))).filter((t):t is Track=>!!t);}
export async function playQueued(track:Track){if(!queue.value.includes(track.id))return;queueRequest++;await load(track,true);}
export function formatTime(seconds:number){if(!Number.isFinite(seconds))return '—:—';seconds=Math.max(0,Math.floor(seconds));return `${Math.floor(seconds/60)}:${String(seconds%60).padStart(2,'0')}`;}

const stopRefresh=watch(libraryRevision,async()=>{const track=currentTrack.value;if(!track||!isTauri())return;try{const updated=await invoke<Track>('player_track',{id:track.id});if(currentTrack.value?.id!==track.id)return;if(updated.path!==track.path&&!isPlaying.value)await load(updated,false,position.value);else {currentTrack.value=updated;if(!isPlaying.value)void cover(updated.id,loadSequence);persist();}}catch{if(!isPlaying.value)available.value=false;}});
if(import.meta.hot)import.meta.hot.dispose(()=>{stopRefresh();persist();audio?.pause();if(audio)audio.src='';window.removeEventListener('beforeunload',persist);window.removeEventListener('pagehide',persist);});

/** 임시 음원도 같은 재생바로 조작하고 종료하면 원래 큐와 위치로 돌아간다. */
export async function playPreview(track:Track,ids:readonly string[]){initializePlayer();if(!previewMode.value)previewBackup={track:currentTrack.value,position:position.value,queue:[...queue.value],original:[...originalQueue.value],source:queueSource.value};previewMode.value=true;queueRequest++;queueSource.value=null;originalQueue.value=[...new Set([track.id,...ids])];queue.value=[...originalQueue.value];await load(track,true);}
export async function closePreview(){if(!previewMode.value)return;audio?.pause();const backup=previewBackup;queueRequest++;previewMode.value=false;previewBackup=null;queue.value=backup?.queue??[];originalQueue.value=backup?.original??[];queueSource.value=backup?.source??null;if(backup?.track)await load(backup.track,false,backup.position);else{loadSequence++;if(audio){audio.src='';audio.load();}currentTrack.value=null;playerCover.value='';position.value=0;duration.value=0;available.value=false;mediaReady.value=false;persist();}}


export function focusPlayerTrack(){if(compactPlayer.value)void invoke('player_window_restore').catch(e=>notify(String(e),'error'));if(!currentTrack.value)return;if(previewMode.value){activePage.value='downloads';downloadFocus.value=currentTrack.value.id.replace('draft:','');}else requestTrackFocus(currentTrack.value);}
export function editPlayerTrack(track:Track){if(compactPlayer.value)void invoke('player_window_restore').catch(e=>notify(String(e),'error'));requestInlineEdit(track);}
