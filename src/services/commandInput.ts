/** 통합검색은 경량 목록을 공유하고 표시할 트랙만 상세 조회한다. URL은 검색어와 분리한다. */
import {invoke} from '@tauri-apps/api/core';
import {libraryRevision,type Track} from '../composables/useLibrary';
export type SearchEntity={key:string;name:string;artist:string;year:number|null;count:number;durationMs:number;coverIds:string[]};
export type SearchResult={tracks:Track[];trackCount:number;artists:SearchEntity[];albums:SearchEntity[]};
type Index={id:string;name:string};
let cached:{text:string;revision:number;data:Promise<{ids:Index[];artists:SearchEntity[];albums:SearchEntity[]}>}|undefined;
export async function searchLibrary(text:string,limit=100):Promise<SearchResult>{
 text=text.trim();if(!text)return {tracks:[],trackCount:0,artists:[],albums:[]};
 if(!cached||cached.text!==text||cached.revision!==libraryRevision.value){const entry={text,revision:libraryRevision.value,data:Promise.all([invoke<Index[]>('library_index',{query:text,kind:'all',sort:'title'}),invoke<SearchEntity[]>('entity_list',{kind:'artist',query:text}),invoke<SearchEntity[]>('entity_list',{kind:'album',query:text})]).then(([ids,artists,albums])=>({ids,artists,albums}))};cached=entry;entry.data.catch(()=>{if(cached===entry)cached=undefined;});}
 const data=await cached.data;const ids=data.ids.slice(0,limit).map(row=>row.id);return {tracks:ids.length?await invoke<Track[]>('library_rows',{ids}):[],trackCount:data.ids.length,artists:data.artists,albums:data.albums};
}
export function looksLikeUrl(text:string){return /^(?:[a-z][a-z\d+.-]*:|(?:www\.|music\.|m\.)?youtube\.com\/|youtu\.be\/)/i.test(text.trim());}
export function parseYoutubeLink(input:string):{url:string;videoId:string|null;playlistId:string|null}|null{
 try{const text=input.trim();const url=new URL(/^https?:\/\//i.test(text)?text:'https://'+text);if(!['https:','http:'].includes(url.protocol)||url.username||url.password||url.port)return null;const host=url.hostname.toLowerCase();if(!['youtube.com','www.youtube.com','m.youtube.com','music.youtube.com','youtu.be'].includes(host))return null;const parts=url.pathname.split('/').filter(Boolean);const raw=host==='youtu.be'?parts[0]:url.searchParams.get('v')||(['shorts','embed','live'].includes(parts[0]??'')?parts[1]:null);const videoId=raw&&/^[\w-]{11}$/.test(raw)?raw:null;const list=url.searchParams.get('list');const playlistId=list&&/^[\w-]{2,200}$/.test(list)?list:null;if(!videoId&&!playlistId)return null;url.protocol='https:';return {url:url.href,videoId,playlistId};}catch{return null;}
}
