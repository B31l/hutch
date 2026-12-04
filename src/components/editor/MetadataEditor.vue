<!-- 클릭 좌표에 열리는 편집 카드. 키보드 편집과 파일 속성 표시를 분리한다. -->

<script setup lang="ts">

import { computed, nextTick, onBeforeUnmount, onMounted, ref } from 'vue';

import {copyText,copyImage,pasteImage} from '../../services/clipboard';
import { invoke } from '@tauri-apps/api/core';

import { listen } from '@tauri-apps/api/event';

import ScrollRail from "../shared/ScrollRail.vue";
import type { Track } from '../../composables/useLibrary';

type Detail={track:Track;cover:string|null;size:number;bitrate:number;tags:string;relations:string;related?:[string,string][]};

type Change={id:string;commitId:string;created:number;direction:string;before:Record<string,unknown>;after:Record<string,unknown>;state:string;error:string};

const scrollViewport=ref<HTMLElement|null>(null);
const data=ref<Detail|null>(null),tab=ref('ID3'),active=ref(''),draft=ref(''),error=ref(''),saving=ref(false),loading=ref(false),history=ref<Change[]>([]),suggestions=ref<[string,number][]>([]),choice=ref(-1),imageOpen=ref(false),input=ref<HTMLInputElement|null>(null);

const fields=[['title','제목'],['artist','아티스트'],['sourceUrl','원본 링크'],['description','설명'],['album','앨범'],['albumArtist','앨범 아티스트'],['year','연도'],['trackNumber','트랙 번호']];

const suggestionStyle=ref<Record<string,string>>({});
const commit=ref(crypto.randomUUID());let sequence=0,suggestSequence=0;let suggestionTimer:ReturnType<typeof setTimeout>;let cleanups:(()=>void)[]=[];let disposed=false;

const fileStem=computed(()=>data.value?.track.fileName.replace(/\.[^.]+$/,'')??'');

const editable=computed(()=>/\.mp3$/i.test(data.value?.track.fileName??''));

function value(field:string):unknown {if(!data.value)return null;if(field==='fileName')return fileStem.value;if(field==='cover')return data.value.cover;if(field==='tags'||field==='relations')return data.value[field];return (data.value.track.metadata as unknown as Record<string,unknown>)[field];}

function label(field:string){return fields.find(v=>v[0]===field)?.[1]??({cover:'커버',fileName:'파일명',tags:'태그',relations:'연관곡'} as Record<string,string>)[field]??field;}

async function load(id:string,keyboard=false){const token=++sequence;loading.value=true;error.value='';active.value='';suggestions.value=[];imageOpen.value=false;try{const result=await invoke<Detail>('editor_detail',{id});if(token===sequence){data.value=result;commit.value=crypto.randomUUID();if(tab.value==='이력')await loadHistory();if(keyboard){loading.value=false;tab.value='ID3';await nextTick();await begin('title');}}}catch(e){if(token===sequence)error.value=String(e);}finally{if(token===sequence)loading.value=false;}}

async function loadHistory(){if(data.value)history.value=await invoke<Change[]>('editor_history',{id:data.value.track.id});}

async function selectTab(name:string){if(!await finish())return;tab.value=name;if(name==='이력')await loadHistory();}

async function begin(field:string){if(saving.value||(!editable.value&&!['tags','relations'].includes(field)))return;if(active.value===field)return;if(!await finish())return;active.value=field;draft.value=String(value(field)??'');error.value='';suggestions.value=[];await nextTick();input.value=document.querySelector<HTMLInputElement>('.editing input');input.value?.focus();input.value?.select();}

async function performSave(field:string,newValue:unknown){if(!data.value||saving.value)return false;const id=data.value.track.id;const expected=value(field);if(JSON.stringify(expected)===JSON.stringify(newValue)){active.value='';suggestions.value=[];return true;}saving.value=true;error.value='';try{const result=await invoke<Detail>('editor_save',{edit:{id,field,value:newValue,expected,commitId:commit.value}});if(data.value?.track.id===id)data.value=result;active.value='';suggestions.value=[];return true;}catch(e){error.value=String(e);return false;}finally{saving.value=false;}}

let pendingSave:Promise<boolean>|null=null;

async function save(field:string,newValue:unknown){if(pendingSave)return pendingSave;pendingSave=performSave(field,newValue);try{return await pendingSave;}finally{pendingSave=null;}}

async function finish(){if(!active.value)return true;if(pendingSave)return pendingSave;const field=active.value;const v=['year','trackNumber'].includes(field)?(draft.value.trim()?Number(draft.value):null):draft.value;return save(field,v);}

function blur(){setTimeout(()=>{if(!document.activeElement?.closest('.editing'))void finish();},0);}

function cancel(){active.value='';suggestions.value=[];error.value='';suggestSequence++;}

function query(){clearTimeout(suggestionTimer);const token=++suggestSequence;choice.value=-1;if(!['artist','album','albumArtist'].includes(active.value)||!draft.value.trim()){suggestions.value=[];return;}suggestionTimer=setTimeout(async()=>{const result=await invoke<[string,number][]>('editor_suggestions',{field:active.value,query:draft.value});if(token===suggestSequence){suggestions.value=result;await nextTick();positionSuggestions();}},100);}

function positionSuggestions(){
 const control=input.value,viewport=scrollViewport.value;if(!control||!viewport||!suggestions.value.length)return;
 const field=control.closest('.field') as HTMLElement|null;if(!field)return;
 const box=control.getBoundingClientRect(),bounds=viewport.getBoundingClientRect();const below=bounds.bottom-box.bottom-4,above=box.top-bounds.top-4;const upward=below<Math.min(200,suggestions.value.length*28+8)&&above>below;
 suggestionStyle.value={top:upward?'auto':control.offsetTop+control.offsetHeight+'px',bottom:upward?field.offsetHeight-control.offsetTop+'px':'auto',maxHeight:Math.max(28,Math.min(200,upward?above:below))+'px'};
}
function pick(text:string){draft.value=text;suggestions.value=[];input.value?.focus();}

function key(event:KeyboardEvent){if(event.isComposing)return;if(event.key==='Tab'){event.preventDefault();void advance(event.shiftKey?-1:1);}else if(event.key==='Escape'){event.preventDefault();cancel();}else if(['ArrowDown','ArrowUp'].includes(event.key)&&suggestions.value.length){event.preventDefault();choice.value=(choice.value+(event.key==='ArrowDown'?1:-1)+suggestions.value.length)%suggestions.value.length;}else if(event.key==='Enter'){event.preventDefault();if(choice.value>=0&&suggestions.value[choice.value]){pick(suggestions.value[choice.value]![0]);choice.value=-1;}else void finish();}}

const recentEnabled=ref(localStorage.getItem('recent-enabled')!=='false'),emptyOnly=ref(localStorage.getItem('recent-empty')!=='false');

function settings(){localStorage.setItem('recent-enabled',String(recentEnabled.value));localStorage.setItem('recent-empty',String(emptyOnly.value));}

async function recent(field:string){if(!recentEnabled.value||field==='sourceUrl'||field==='fileName'||(emptyOnly.value&&value(field)!==null&&value(field)!==''))return;if(!await finish())return;let v=await invoke<unknown>('editor_recent',{field});if(v===null)return;if(field==='trackNumber')v=Number(v)+1;await save(field,v);}

async function close(returnFocus=true){if(await finish())await invoke('close_track_editor',{returnFocus});else await invoke('editor_focus');}

let dialogOpen=false,dismissing=false;

async function dismiss(){await new Promise(resolve=>setTimeout(resolve,100));if(dialogOpen||dismissing||document.hasFocus())return;dismissing=true;try{await close(false);}finally{dismissing=false;}}

async function advance(direction:number){const order=tab.value==='ID3'?['fileName',...fields.map(([key])=>key!)]:['tags'];const index=order.indexOf(active.value);if(!await finish())return;const field=order[index+direction];if(field)await begin(field);else document.querySelector<HTMLButtonElement>(direction>0?'.menu-actions button:not(:disabled)':'nav button')?.focus();}

function globalKey(event:KeyboardEvent){if(event.isComposing)return;if(event.key==='Enter'&&event.ctrlKey){event.preventDefault();event.stopPropagation();void close();}else if(event.key==='Escape'){event.preventDefault();event.stopPropagation();if(confirmDelete.value){confirmDelete.value=false;return;}if(active.value){cancel();document.querySelector<HTMLButtonElement>('.field .value')?.focus();}else void close();}}



async function choose(){dialogOpen=true;try{const {open}=await import('@tauri-apps/plugin-dialog');const path=await open({multiple:false,filters:[{name:'이미지',extensions:['jpg','jpeg','png','webp']}]});if(!path)return;const {readFile}=await import('@tauri-apps/plugin-fs');const bytes=await readFile(path);if(bytes.length>20_000_000){error.value='이미지는 20MB 이하만 지원합니다.';return;}const ext=path.split('.').pop()?.toLowerCase();const blob=new Blob([bytes],{type:ext==='png'?'image/png':ext==='webp'?'image/webp':'image/jpeg'});const reader=new FileReader();reader.onload=()=>{void save('cover',reader.result);imageOpen.value=false;};reader.readAsDataURL(blob);}finally{dialogOpen=false;}}

async function paste(){try{await save('cover',await pasteImage());imageOpen.value=false;}catch(e){error.value=String(e);}}
async function copy(){if(!data.value?.cover)return;try{await copyImage(data.value.cover);copied.value=true;setTimeout(()=>copied.value=false,1200);}catch(e){error.value=String(e);}}
const imageSize=ref<[number,number]>([0,0]);

const copied=ref(false),confirmDelete=ref(false),linkCopied=ref(false),relationQuery=ref(''),relationCandidates=ref<Track[]>([]);

async function action(command:string){if(!data.value)return;try{await invoke(command,{id:data.value.track.id});}catch(e){error.value=String(e);}}

async function copyLink(){if(!data.value?.track.metadata.sourceUrl)return;try{await copyText(data.value.track.metadata.sourceUrl);linkCopied.value=true;setTimeout(()=>linkCopied.value=false,1200);}catch(e){error.value=String(e);}}

async function findRelations(){if(!relationQuery.value.trim()){relationCandidates.value=[];return;}const q=relationQuery.value;const rows=await invoke<Track[]>('library_tracks',{query:q,offset:0});if(q===relationQuery.value)relationCandidates.value=rows.filter(t=>t.id!==data.value?.track.id&&!data.value?.related?.some(([id])=>id===t.id)).slice(0,8);}

async function link(id:string,remove=false){if(!data.value)return;const ids=(data.value.related??[]).map(([key])=>key).filter(key=>key!==id);if(!remove)ids.push(id);if(await save('relations',JSON.stringify(ids))){relationQuery.value='';relationCandidates.value=[];}}



async function restore(change:Change,field:string){if(saving.value||!data.value)return;saving.value=true;error.value='';try{data.value=await invoke<Detail>('editor_restore',{id:data.value.track.id,changeId:change.id,field});await loadHistory();}catch(e){error.value=String(e);}finally{saving.value=false;}}

function display(v:unknown){if(v===null||v==='')return '—';if(typeof v==='string'&&v.startsWith('data:'))return '이미지';return String(v);}

function outside(e:MouseEvent){if(!(e.target as HTMLElement).closest('button,input,.field'))void finish();if(!(e.target as HTMLElement).closest('.cover'))imageOpen.value=false;}

onMounted(async()=>{

 document.addEventListener('pointerdown',outside);window.addEventListener('keydown',globalKey,true);

 const selection=async(e:{payload:string|{id:string;keyboard:boolean}})=>{const selected=typeof e.payload==='string'?{id:e.payload,keyboard:false}:e.payload;if(await finish())await load(selected.id,selected.keyboard);};

 for(const [name,callback] of [['track-editor-selection',selection],['editor-dismiss',()=>void dismiss()],['editor-close-request',()=>void close()]] as const){const stop=await listen(name,callback as never);if(disposed)stop();else cleanups.push(stop);}

 const selected=await invoke<string|{id:string;keyboard:boolean}|null>('editor_selection');if(selected&&!disposed)await load(typeof selected==='string'?selected:selected.id,typeof selected==='string'?false:selected.keyboard);

});

onBeforeUnmount(()=>{disposed=true;sequence++;clearTimeout(suggestionTimer);cleanups.forEach(f=>f());document.removeEventListener('pointerdown',outside);window.removeEventListener('keydown',globalKey,true);});

</script>

<template>

 <section class="editor" :aria-busy="saving||loading">

  <header @mousedown.left="($event.target as HTMLElement).closest('button')?null:invoke('editor_drag')"><strong :title="data?.track.fileName">{{fileStem||'메타데이터'}}</strong><button aria-label="편집창 닫기" @click="close()">×</button></header>

  <nav><button v-for="name in ['ID3','사용자 정의','이력']" :key="name" :aria-current="tab===name?'page':undefined" @click="selectTab(name)">{{name}}</button></nav>

  <div class="editor-body"><main ref="scrollViewport" @scroll="positionSuggestions" v-if="data" :inert="saving||loading">

   <template v-if="tab==='ID3'">

    <div class="identity"><div class="cover" @contextmenu.prevent="recent('cover')"><button class="image" :disabled="!editable" aria-label="커버 편집" @click="imageOpen=!imageOpen"><img v-if="data.cover" :src="data.cover" alt="트랙 커버" @load="imageSize=[($event.target as HTMLImageElement).naturalWidth,($event.target as HTMLImageElement).naturalHeight]"/><span v-else>＋</span></button><small v-if="data.cover" class="image-size">{{imageSize[0]}} × {{imageSize[1]}}</small><div v-if="editable" class="cover-actions" :class="{open:imageOpen}"><button title="파일에서 선택" @click="choose">파일</button><button title="클립보드에서 붙여넣기" @click="paste">붙여넣기</button><button v-if="data.cover" title="복사" @click="copy">{{copied?'✓':'복사'}}</button><button v-if="data.cover" class="danger" title="커버 삭제" @click="confirmDelete=true">삭제</button></div></div>

    <div class="field" :class="{editing:active==='fileName'}"><span>파일명</span><input v-if="active==='fileName'" v-model="draft" aria-label="파일명" @keydown="key" @blur="blur"/><button v-else class="value" :title="fileStem" :disabled="!editable" @click="begin('fileName')">{{fileStem}}</button></div>

    </div><div v-for="[field,name] in fields" :key="field" class="field" :class="{editing:active===field,divider:field==='album'}" @contextmenu.prevent="recent(field!)"><span>{{name}}</span><template v-if="active===field"><input v-model="draft" :aria-label="name" @input="query" @keydown="key" @blur="blur"/><ul v-if="suggestions.length" class="suggestions" :style="suggestionStyle"><li v-for="([text,count],i) in suggestions" :key="text"><button :class="{chosen:choice===i}" @mousedown.prevent="pick(text)"><span :title="text">{{text}}</span><small>{{count}}</small></button></li></ul></template><button v-else class="value" :title="String(value(field!)??'')" :disabled="!editable" @click="begin(field!)">{{value(field!)||'—'}}</button></div>



   </template>

   <template v-else-if="tab==='사용자 정의'"><div v-for="[field,name] in [['tags','태그']]" :key="field" class="field" :class="{editing:active===field}"><span>{{name}}</span><input v-if="active===field" v-model="draft" :aria-label="name" @keydown="key" @blur="blur"/><button v-else class="value" :title="String(value(field!)??'')" @click="begin(field!)">{{value(field!)||'—'}}</button></div><div class="relation-list"><span>연관곡</span><div v-for="[id,title] in data.related??[]" :key="id"><span :title="title">{{title}}</span><button aria-label="연관곡 연결 해제" @click="link(id,true)">×</button></div><input v-model="relationQuery" aria-label="연관곡 검색" @input="findRelations"/><button v-for="track in relationCandidates" :key="track.id" class="candidate" @click="link(track.id)">{{track.metadata.title}}</button></div><hr/><label><input v-model="recentEnabled" type="checkbox" @change="settings"/>우클릭으로 최근 값 사용</label><label><input v-model="emptyOnly" type="checkbox" :disabled="!recentEnabled" @change="settings"/>빈 항목에만 허용</label></template>

   <template v-else><article v-for="change in history" :key="change.id" class="change"><div><strong>{{change.direction}}</strong><small>{{new Date(change.created).toLocaleString()}}</small></div><small>{{change.state}} {{change.error}}</small><div v-for="(v,field) in change.after" :key="field" class="change-field" v-show="JSON.stringify(v)!==JSON.stringify(change.before[field])"><span>{{label(String(field))}}: {{display(change.before[field])}} → {{display(v)}}</span><button v-if="change.state==='완료' && ['fileName','cover','tags','relations',...fields.map(v=>v[0])].includes(String(field))" @click="restore(change,String(field))">복구</button></div></article><p v-if="!history.length">변경 이력 없음</p></template>

  </main><ScrollRail :viewport="scrollViewport" label="편집 내용 위치"/></div>

  <span class="menu-actions"><button title="파일 탐색기에서 열기" aria-label="파일 탐색기에서 열기" @click="action('editor_reveal')">탐색기</button><button title="YouTube에서 열기" aria-label="YouTube에서 열기" :disabled="!data?.track.metadata.sourceUrl" @click="action('editor_open_source')">YouTube</button><button title="원본 링크 복사" aria-label="원본 링크 복사" :disabled="!data?.track.metadata.sourceUrl" @click="copyLink">{{linkCopied?'✓':'링크 복사'}}</button></span>

  <aside v-if="data" class="file-meta" aria-label="파일 속성"><small>{{Math.floor(data.track.metadata.durationMs/60000)}}:{{String(Math.floor(data.track.metadata.durationMs/1000)%60).padStart(2,'0')}} · {{(data.size/1048576).toFixed(2)}} MB</small><span class="badges"><span>{{data.track.fileName.split('.').pop()?.toUpperCase()}}</span><span v-if="data.bitrate">{{data.bitrate}} KBPS</span></span></aside>

  <footer :class="{error}">{{error||(saving?'저장 중':loading?'불러오는 중':editable?'자동 저장':'MP3 외 파일은 읽기 전용')}}</footer>

  <div v-if="confirmDelete" class="confirm" role="alertdialog" aria-label="커버 삭제"><p>파일 커버를 삭제할까요?</p><div><button @click="confirmDelete=false">취소</button><button class="confirm-danger" @click="confirmDelete=false;save('cover',null)">확인</button></div></div>

 </section>

</template>

<style scoped>

.quick{display:flex;gap:4px;margin-left:auto;align-items:center}.quick button{width:22px;height:28px}.relation-list{margin-top:12px}.relation-list>span{font-size:var(--font-size-small);color:var(--color-muted)}.relation-list>div{display:flex;gap:8px;align-items:center;height:28px}.relation-list>div>span{overflow:hidden;text-overflow:ellipsis;white-space:nowrap;flex:1}.relation-list>input{height:28px;width:100%;border:1px solid var(--color-border);line-height:26px;padding:0 5px;color:var(--color-text);background:var(--color-surface);margin-top:6px}.relation-list .candidate{display:block;width:100%;height:28px;text-align:left;overflow:hidden;text-overflow:ellipsis;white-space:nowrap}

.editor-body{position:relative;flex:1;min-height:0;overflow:hidden}.editor-body>main{height:100%}
.editor{height:100%;display:flex;flex-direction:column;border:1px solid var(--color-border);background:var(--color-surface)}

header{height:40px;flex-shrink:0;display:flex;align-items:center;border-bottom:1px solid var(--color-border);padding-left:12px;gap:8px;background:var(--palette-canvas)}header strong{flex:1;min-width:0;overflow:hidden;text-overflow:ellipsis;white-space:nowrap;font-size:var(--font-size-brand)}button{color:var(--color-text);background:transparent;border:0}button:hover{background:var(--palette-subtle)}button:disabled{color:var(--color-disabled)}header button{height:39px;width:40px}nav{height:40px;flex-shrink:0;display:flex;border-bottom:1px solid var(--color-border);padding:0 12px;gap:12px}nav button{height:39px;padding:0;position:relative;font-size:var(--font-size-small)}nav button[aria-current]::after{content:'';position:absolute;bottom:0;left:0;right:0;height:2px;background:var(--color-text)}

main{flex:1;min-height:0;overflow:auto;scrollbar-width:none;padding:12px}main::-webkit-scrollbar{display:none}.cover{position:relative;width:112px;height:112px;margin:0 auto 8px}.image{display:grid;place-items:center;width:100%;height:100%;background:var(--palette-canvas);padding:0}.image img{width:100%;height:100%;object-fit:contain}.image:hover img{filter:brightness(.7)}.image-size{position:absolute;bottom:0;left:0;right:0;text-align:center;background:var(--color-surface);pointer-events:none}.cover-actions{opacity:0;pointer-events:none;position:absolute;bottom:0;left:50%;transform:translateX(-50%);display:flex;background:var(--color-surface);border:1px solid var(--color-border);white-space:nowrap}.cover:hover .cover-actions,.cover:focus-within .cover-actions,.cover-actions.open{opacity:1;pointer-events:auto}.cover-actions button{height:28px;line-height:var(--line-height-body);padding:0 8px;font-size:var(--font-size-small)}.danger:hover{background:var(--color-danger);color:var(--color-on-accent)}

.field{position:relative;display:grid;grid-template-columns:80px minmax(0,1fr);align-items:center;min-height:28px}.field>span{color:var(--color-muted);font-size:var(--font-size-small)}.value,.field>input{width:100%;height:28px;min-width:0;border:1px solid transparent;padding:0 5px;line-height:26px;text-align:left;white-space:nowrap;overflow:hidden;text-overflow:ellipsis;font-size:var(--font-size-body)}.field>input{background:var(--color-surface);color:var(--color-text);border-color:var(--color-accent);outline:none}.divider{border-top:1px solid var(--color-border);padding-top:8px;margin-top:8px}.suggestions{list-style:none;position:absolute;top:100%;left:80px;right:0;z-index:5;padding:3px 0;margin:0;background:var(--color-surface);border:1px solid var(--color-border);max-height:200px;overflow:auto}.suggestions button{display:flex;justify-content:space-between;gap:8px;width:100%;height:28px;line-height:var(--line-height-body);padding:0 5px}.suggestions span{overflow:hidden;text-overflow:ellipsis;white-space:nowrap}.chosen{background:var(--color-selected)}small{font-size:var(--font-size-small);color:var(--color-muted)}.properties{display:grid;grid-template-columns:80px 1fr;gap:0;border-top:1px solid var(--color-border);padding-top:8px;margin:8px 0 0}.properties dt,.properties dd{margin:0;height:26px;display:flex;align-items:center}.properties dt{color:var(--color-muted);font-size:var(--font-size-small)}.properties dd{padding-left:5px}footer{min-height:28px;max-height:80px;overflow:auto;flex-shrink:0;border-top:1px solid var(--color-border);padding:4px 12px;line-height:18px;color:var(--color-muted);font-size:var(--font-size-small)}footer.error{color:var(--color-danger)}label{display:flex;align-items:center;gap:6px;min-height:28px;font-size:var(--font-size-small)}hr{border:0;border-top:1px solid var(--color-border);margin:12px 0}.change{border-bottom:1px solid var(--color-border);padding:10px 0}.change>div:first-child{display:flex;justify-content:space-between;gap:8px}.change-field{display:flex;align-items:center;gap:8px;margin-top:6px}.change-field span{flex:1;min-width:0;overflow-wrap:anywhere;font-size:var(--font-size-small)}.change-field button{height:28px;line-height:var(--line-height-body);border:1px solid var(--color-border);flex-shrink:0;padding:0 8px}.confirm{position:absolute;inset:0;display:flex;flex-direction:column;justify-content:center;align-items:center;background:var(--color-surface)}.confirm>div{display:flex;gap:8px}.confirm button{height:28px;line-height:var(--line-height-body);border:1px solid var(--color-border);padding:0 16px}.confirm .confirm-danger{background:var(--color-danger);color:var(--color-on-accent)}

header{height:32px}header button{height:31px;width:32px}nav{height:32px}nav button{height:31px}.identity{display:grid;grid-template-columns:64px minmax(0,1fr);gap:12px;align-items:center;margin-bottom:8px}.identity .cover{width:64px;height:64px;margin:0}.identity .field{display:flex;flex-direction:column;align-items:stretch}.identity .field>span{height:20px}.cover-actions{position:fixed;top:112px;bottom:auto;left:12px;right:12px;transform:none;z-index:10;justify-content:center}.image-size{font-size:var(--font-size-small)}main{padding:10px 12px}.menu-actions{display:flex;align-items:center;height:32px;flex:0 0 32px;gap:0;border-top:1px solid var(--color-border);padding:0 8px}.menu-actions button{height:28px;padding:0 8px;line-height:var(--line-height-body);flex:1;font-size:var(--font-size-small)}.file-meta{display:flex;align-items:center;justify-content:space-between;gap:8px;height:32px;padding:0 12px;border-top:1px solid var(--color-border);flex:0 0 32px}.badges{display:flex;gap:4px}.badges>span{border:1px solid var(--color-border);background:var(--palette-canvas);height:20px;line-height:var(--line-height-small);padding:1px 5px;font-size:var(--font-size-small);color:var(--color-muted)}

</style>

