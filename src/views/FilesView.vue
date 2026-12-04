<!-- 전체 목록을 연속 스크롤한다. 상세는 200행씩 교체하고 선택은 곡 ID로 보존한다. -->
<script setup lang="ts">
import {computed,nextTick,onBeforeUnmount,onMounted,ref,shallowRef,watch} from 'vue';
import {invoke,isTauri} from '@tauri-apps/api/core';
import {copyText} from '../services/clipboard';
import {prepareEditAction} from '../services/editActionGate';
import ConfirmAction from '../components/shared/ConfirmAction.vue';
import InlineMetadataEditor from '../components/editor/InlineMetadataEditor.vue';
import {inlineEditRequest,trackFocusRequest} from '../composables/useInlineEdit';
import {library,libraryRevision,acceptFile,type Track} from '../composables/useLibrary';
import {query,libraryView,showConnections,selectionCount,localListFocus} from '../composables/useWorkspace';
import {notify} from '../composables/useNotifications';
import {likedIds,flagsRevision,recentRevision,toggleLike} from '../composables/useTrackFlags';
import SearchHighlight from '../components/shared/SearchHighlight.vue';
import PlayingMark from '../components/shared/PlayingMark.vue';
import ScrollRail from '../components/shared/ScrollRail.vue';
import {currentTrack,isPlaying,playTrack} from '../composables/usePlayer';
import {viewMode,rowHeight} from '../composables/useViewOptions';
type Entry={id:string;name:string};type Sort='fileName'|'album'|'artist'|'title';
const columns:[Sort,string][]=[['fileName','파일명'],['title','제목'],['artist','아티스트'],['album','앨범']];
const validSort=['fileName','album','artist','title'];
const savedSort=localStorage.getItem('hutch-list-sort');const sort=ref<Sort>(viewMode.value==='details'&&validSort.includes(savedSort??'')?savedSort as Sort:'fileName');
const index=shallowRef<Entry[]>([]),tracks=shallowRef<Track[]>([]),offset=ref(0),selected=shallowRef(new Set<string>()),focused=ref(''),editingId=ref(''),editMode=ref(false);
const inlineEditor=ref<InstanceType<typeof InlineMetadataEditor>|null>(null),scrollViewport=ref<HTMLElement|null>(null);
const orderedSelection=computed(()=>index.value.filter(row=>selected.value.has(row.id)).map(row=>row.id));
const bulkIds=shallowRef<string[]|undefined>(undefined);
const railEntries=computed(()=>index.value);
const remaining=computed(()=>Math.max(0,index.value.length-offset.value-tracks.value.length));
const filesRoot=ref<HTMLElement|null>(null);let startupFocused=false;
let disposed=false,indexRequest=0,rowsRequest=0,frame=0,timer:ReturnType<typeof setTimeout>|undefined,navigation=Promise.resolve();
const confirmTrash=ref(false),trashIds=ref<string[]>([]),trashing=ref(false);
const menu=ref<{track:Track;x:number;y:number}|null>(null);
watch(()=>selected.value.size,n=>selectionCount.value=n,{immediate:true});
function canSelect(){if(inlineEditor.value?.hasChanges()){notify('변경 내용을 적용하거나 편집을 닫아 주세요.','warning');return false;}return true;}
async function loadWindow(first:number,force=false){
 first=Math.max(0,Math.min(first,Math.max(0,index.value.length-1)));
 if(!force&&tracks.value.length&&first>=offset.value+20&&first+Math.ceil((scrollViewport.value?.clientHeight??480)/rowHeight.value)<offset.value+tracks.value.length-20)return;
 const start=Math.max(0,Math.min(Math.floor(Math.max(0,first-50)/100)*100,Math.max(0,index.value.length-200)));
 if(!force&&start===offset.value&&tracks.value.length)return;
 const request=++rowsRequest,version=indexRequest,ids=index.value.slice(start,start+200).map(t=>t.id);
 const rows=ids.length?await invoke<Track[]>('library_rows',{ids}):[];
 if(disposed||request!==rowsRequest||version!==indexRequest)return;
 offset.value=start;tracks.value=rows;
}
async function load(reset=false){const request=++indexRequest;++rowsRequest;if(!isTauri())return;
 try{const rows=await invoke<Entry[]>('library_index',{query:query.value,kind:libraryView.value,sort:sort.value});if(disposed||request!==indexRequest)return;
 index.value=rows;if(!rows.some(r=>r.id===focused.value))focused.value=rows[0]?.id??'';const alive=new Set(rows.map(r=>r.id));selected.value=new Set([...selected.value].filter(id=>alive.has(id)));
 if(reset&&scrollViewport.value)scrollViewport.value.scrollTop=0;
 const first=Math.floor((scrollViewport.value?.scrollTop??0)/rowHeight.value);await loadWindow(first,true);
 await nextTick();if(!startupFocused&&!disposed&&(document.activeElement===document.body||document.activeElement===filesRoot.value)){const row=filesRoot.value?.querySelector<HTMLElement>('tr[data-track-id]');if(row){const id=row.dataset.trackId;if(id){focused.value=id;selected.value=new Set([id]);}row.focus({preventScroll:true});startupFocused=true;}}
 }catch(e){if(request===indexRequest)notify(String(e),'error');}}
async function focusResults(id=''){
 clearTimeout(timer);timer=undefined;await load(true);if(disposed||document.activeElement instanceof HTMLInputElement||document.activeElement instanceof HTMLTextAreaElement)return;
 if(inlineEditor.value?.hasChanges()){inlineEditor.value.focus();return;}
 const target=index.value.some(r=>r.id===id)?id:index.value.some(r=>r.id===focused.value)?focused.value:index.value[0]?.id;
 if(!target){(filesRoot.value?.querySelector<HTMLElement>('.empty button')??filesRoot.value)?.focus({preventScroll:true});return;}
 if(!await ensureVisible(target,false)||disposed)return;
 focused.value=target;if(!editMode.value)selected.value=new Set([target]);await nextTick();filesRoot.value?.querySelector<HTMLElement>(`tr[data-track-id="${target}"]`)?.focus({preventScroll:true});startupFocused=true;
}
watch(localListFocus,request=>{void focusResults(request.id);});
function fallbackKey(event:KeyboardEvent){if(event.defaultPrevented||event.isComposing||event.ctrlKey||event.metaKey||event.altKey||event.target!==document.body&&event.target!==document.documentElement&&event.target!==filesRoot.value)return;if(!['ArrowDown','ArrowUp','Enter','F2'].includes(event.key))return;event.preventDefault();void focusResults().then(()=>{if(event.key==='Enter'||event.key==='F2'){const track=tracks.value.find(t=>t.id===focused.value);if(track)void rowKey(event,track);}});}
function scheduleLoad(){clearTimeout(timer);timer=setTimeout(()=>{timer=undefined;void load();},0);}
function scrolled(){if(frame)return;frame=requestAnimationFrame(()=>{frame=0;void loadWindow(Math.floor((scrollViewport.value?.scrollTop??0)/rowHeight.value)).catch(e=>notify(String(e),'error'));});}
watch(query,()=>{selected.value=new Set();clearTimeout(timer);++indexRequest;++rowsRequest;timer=setTimeout(()=>{timer=undefined;void load(true);},160);});
watch(libraryView,()=>{selected.value=new Set();void load(true);});
watch([libraryRevision,()=>libraryView.value==='liked'?flagsRevision.value:libraryView.value==='recent'?recentRevision.value:0],scheduleLoad,{immediate:true});
watch(()=>library.value.root,()=>{selected.value=new Set();editMode.value=false;editingId.value='';void load(true);});
async function changeSort(field:Sort){if(!await prepareEditAction())return;sort.value=field;localStorage.setItem('hutch-list-sort',field);await load(true);}
async function syncEditor(focus=true){if(!editMode.value)return;bulkIds.value=orderedSelection.value.length>1?[...orderedSelection.value]:undefined;const id=orderedSelection.value[0];if(!id){closeEditor();return;}editingId.value=orderedSelection.value.length>1?id:focused.value&&selected.value.has(focused.value)?focused.value:id;await nextTick();await ensureVisible(editingId.value,false);if(focus)inlineEditor.value?.focus();}
function closeEditor(){const id=focused.value||editingId.value;editMode.value=false;editingId.value='';void nextTick(()=>document.querySelector<HTMLElement>(`tr[data-track-id="${id}"]`)?.focus({preventScroll:true}));}
async function edit(track:Track,event?:MouseEvent){if(!await prepareEditAction()||!canSelect())return;selected.value=new Set([track.id]);focused.value=track.id;editMode.value=true;await syncEditor();if(!event)await ensureVisible(track.id,false);}
async function selectOne(id:string,focus=false){if(!await prepareEditAction()||!canSelect())return;selected.value=new Set([id]);focused.value=id;await syncEditor();if(focus)await ensureVisible(id,false);}
async function clickRow(track:Track,event:MouseEvent){if(suppressClick){suppressClick=false;return;}if(event.ctrlKey)return;navigation=navigation.then(()=>selectOne(track.id));}
async function ensureVisible(id:string,center=true){let position=index.value.findIndex(t=>t.id===id);
 if(position<0){query.value='';libraryView.value='all';await load();position=index.value.findIndex(t=>t.id===id);}if(position<0)return false;
 const viewport=scrollViewport.value;if(!viewport)return false;
 if(center)viewport.scrollTop=position*rowHeight.value-(viewport.clientHeight-rowHeight.value*2)/2;
 else {const top=position*rowHeight.value,bottom=top+rowHeight.value;if(top<viewport.scrollTop)viewport.scrollTop=top;else if(bottom>viewport.scrollTop+viewport.clientHeight-rowHeight.value)viewport.scrollTop=bottom-viewport.clientHeight+rowHeight.value;}
 await loadWindow(position);await nextTick();return true;
}
async function revealEditor(field:string){const id=orderedSelection.value[0]??editingId.value;if(await ensureVisible(id))await inlineEditor.value?.restoreFocus(field);}
function moveEditor(direction:number){navigation=navigation.then(async()=>{if(!await prepareEditAction())return;const position=index.value.findIndex(t=>t.id===editingId.value),entry=index.value[position+direction];if(entry)await selectOne(entry.id,true);});}
function savedTrack(track:Track){tracks.value=tracks.value.map(t=>t.id===track.id?track:t);}
async function applied(){await load();}
async function playRow(track:Track){if(await prepareEditAction(true))await playTrack(track,query.value,sort.value);}
async function rowKey(event:KeyboardEvent,track:Track){
 if(event.ctrlKey&&event.key.toLowerCase()==='a'){event.preventDefault();return;}
 if(event.key==='Delete'){event.preventDefault();await requestTrash();return;}
 if(event.key==='F2'){event.preventDefault();if(editMode.value){if(await prepareEditAction())closeEditor();}else{if(!selected.value.has(track.id))selected.value=new Set([track.id]);editMode.value=true;await syncEditor();}return;}
 if(event.key==='ContextMenu'||event.shiftKey&&event.key==='F10'){event.preventDefault();const box=(event.currentTarget as HTMLElement).getBoundingClientRect();await openMenu({clientX:box.left+160,clientY:box.bottom} as MouseEvent,track);return;}
 if(event.key==='Enter'){event.preventDefault();await playRow(track);return;}
 if(event.ctrlKey&&event.code==='Space'){event.preventDefault();await toggleSelection(track.id);return;}
 let position=index.value.findIndex(t=>t.id===track.id);const page=Math.max(1,Math.floor((scrollViewport.value?.clientHeight??240)/rowHeight.value)-1);
 if(event.key==='ArrowDown')position++;else if(event.key==='ArrowUp')position--;else if(event.key==='PageDown')position+=page;else if(event.key==='PageUp')position-=page;else if(event.key==='Home')position=0;else if(event.key==='End')position=index.value.length-1;else return;
 event.preventDefault();const entry=index.value[Math.max(0,Math.min(position,index.value.length-1))];if(!entry)return;
 if(event.ctrlKey){focused.value=entry.id;await ensureVisible(entry.id,false);}else await selectOne(entry.id,true);
 document.querySelector<HTMLElement>(`tr[data-track-id="${entry.id}"]`)?.focus({preventScroll:true});
}
async function requestTrash(){closeMenu();if(!await prepareEditAction()||!canSelect())return;trashIds.value=orderedSelection.value.length?[...orderedSelection.value]:focused.value?[focused.value]:[];if(trashIds.value.length)confirmTrash.value=true;}
async function trashSelected(){if(trashing.value)return;trashing.value=true;try{const count=await invoke<number>('library_trash',{ids:trashIds.value});if(editingId.value&&trashIds.value.includes(editingId.value))closeEditor();confirmTrash.value=false;notify(`${count}곡 휴지통 이동`);}catch(e){notify(String(e),'error');}finally{trashing.value=false;await load();if(!confirmTrash.value)await focusResults();}}
function viewKey(event:KeyboardEvent){if(event.target instanceof HTMLInputElement||event.target instanceof HTMLTextAreaElement)return;if(event.ctrlKey&&event.key.toLowerCase()==='a'){event.preventDefault();return;}if(event.altKey&&['1','2'].includes(event.key)){event.preventDefault();viewMode.value=event.key==='1'?'simple':'details';}}
async function toggleSelection(id:string){if(!await prepareEditAction()||!canSelect())return;const next=new Set(selected.value);if(next.has(id))next.delete(id);else next.add(id);selected.value=next;focused.value=id;await syncEditor(false);}
// Ctrl로 시작한 드래그는 추가/해제 방향을 고정한다. 같은 행을 다시 지나도 뒤집지 않는다.
let gesture:{pointer:number;startX:number;startY:number;last:number;add:boolean;visited:Set<string>;y:number}|null=null,suppressClick=false,dragFrame=0;
async function pointerDown(event:PointerEvent,track:Track){if(event.button!==0||!event.ctrlKey)return;event.preventDefault();if(!await prepareEditAction()||!canSelect())return;
 const position=index.value.findIndex(t=>t.id===track.id);gesture={pointer:event.pointerId,startX:event.clientX,startY:event.clientY,last:position,add:!selected.value.has(track.id),visited:new Set(),y:event.clientY};suppressClick=true;
 scrollViewport.value?.setPointerCapture(event.pointerId);paint(position);dragFrame=requestAnimationFrame(dragScroll);
}
function paint(position:number){if(!gesture)return;const next=new Set(selected.value);for(let i=Math.min(position,gesture.last);i<=Math.max(position,gesture.last);i++){const id=index.value[i]?.id;if(!id||gesture.visited.has(id))continue;gesture.visited.add(id);if(gesture.add)next.add(id);else next.delete(id);}gesture.last=position;selected.value=next;focused.value=index.value[position]?.id??focused.value;}
function atPointer(y:number){const v=scrollViewport.value;if(!v)return 0;return Math.max(0,Math.min(index.value.length-1,Math.floor((y-v.getBoundingClientRect().top-rowHeight.value+v.scrollTop)/rowHeight.value)));}
function pointerMove(event:PointerEvent){if(!gesture)return;if(!event.ctrlKey){endGesture();return;}gesture.y=event.clientY;paint(atPointer(event.clientY));}
function dragScroll(){const v=scrollViewport.value;if(!gesture||!v)return;const box=v.getBoundingClientRect(),y=gesture.y;const delta=y<box.top+rowHeight.value+24?-12:y>box.bottom-24?12:0;if(delta){v.scrollTop+=delta;paint(atPointer(y));}dragFrame=requestAnimationFrame(dragScroll);}
function endGesture(){if(!gesture)return;const pointer=gesture.pointer;gesture=null;cancelAnimationFrame(dragFrame);if(scrollViewport.value?.hasPointerCapture(pointer))scrollViewport.value.releasePointerCapture(pointer);setTimeout(()=>suppressClick=false,0);void syncEditor(false);}
function closeMenu(){menu.value=null;}
async function openMenu(event:MouseEvent,track:Track){if(!selected.value.has(track.id)){if(!await prepareEditAction()||!canSelect())return;selected.value=new Set([track.id]);focused.value=track.id;await syncEditor(false);}menu.value={track,x:Math.max(8,Math.min(event.clientX,innerWidth-224)),y:Math.max(8,Math.min(event.clientY,innerHeight-180))};await nextTick();document.querySelector<HTMLButtonElement>('.row-menu button')?.focus();}
async function toggleMetadata(track:Track){if(editMode.value){if(await prepareEditAction())closeEditor();}else{if(!selected.value.has(track.id))selected.value=new Set([track.id]);editMode.value=true;await syncEditor();}}
function menuKey(event:KeyboardEvent){const buttons=[...document.querySelectorAll<HTMLButtonElement>('.row-menu button:not(:disabled)')],i=buttons.indexOf(document.activeElement as HTMLButtonElement);if(['ArrowDown','ArrowUp','Home','End'].includes(event.key)){event.preventDefault();buttons[event.key==='Home'?0:event.key==='End'?buttons.length-1:(i+(event.key==='ArrowUp'?-1:1)+buttons.length)%buttons.length]?.focus();}if(event.key==='Escape'){event.preventDefault();closeMenu();document.querySelector<HTMLElement>(`tr[data-track-id="${focused.value}"]`)?.focus({preventScroll:true});}}
async function quick(track:Track,action:string){try{if(action==='like')await toggleLike(track.id);else if(action==='copy')await copyText(track.metadata.sourceUrl!);else await invoke(action==='reveal'?'editor_reveal':'editor_open_source',{id:track.id});}catch(e){notify(String(e),'error');}}
async function useFile(track:Track){try{await acceptFile(track.id);await load();}catch(e){notify(String(e),'error');}}
watch(inlineEditRequest,async track=>{if(!track)return;try{await ensureVisible(track.id);await edit(track);}catch(e){notify(String(e),'error');}finally{inlineEditRequest.value=null;}},{immediate:true});
watch(trackFocusRequest,async track=>{if(!track)return;try{if(!await prepareEditAction()||!canSelect())return;const editing=editMode.value;if(await ensureVisible(track.id)){selected.value=new Set([track.id]);focused.value=track.id;if(editing)await syncEditor();else document.querySelector<HTMLElement>(`tr[data-track-id="${track.id}"]`)?.focus({preventScroll:true});}}catch(e){notify(String(e),'error');}finally{trackFocusRequest.value=null;}},{immediate:true});
// 보기 전환은 항상 파일명을 첫 정렬 기준으로 다시 시작한다.
watch(viewMode,()=>{sort.value='fileName';localStorage.setItem('hutch-list-sort','fileName');void load(true);});
onMounted(()=>{document.addEventListener('pointerdown',closeMenu);window.addEventListener('keydown',fallbackKey);void nextTick(()=>{if(!library.value.root&&document.activeElement===document.body)filesRoot.value?.querySelector<HTMLElement>('.empty button')?.focus({preventScroll:true});});});
onBeforeUnmount(()=>{disposed=true;++indexRequest;++rowsRequest;clearTimeout(timer);cancelAnimationFrame(frame);endGesture();selectionCount.value=0;document.removeEventListener('pointerdown',closeMenu);window.removeEventListener('keydown',fallbackKey);});
</script>
<template>
 <section ref="filesRoot" tabindex="-1" class="files" aria-label="로컬 파일" :style="{'--row-height':rowHeight+'px'}" @keydown="viewKey">
  <div v-if="!library.root" class="empty"><button @click="showConnections('files')">음악 폴더 연결</button></div>
  <div v-else class="table-area"><div ref="scrollViewport" class="table-scroll" @scroll.passive="scrolled" @pointermove="pointerMove" @pointerup="endGesture" @pointercancel="endGesture" @lostpointercapture="endGesture">
   <table :class="{simple:viewMode==='simple'}"><colgroup><col class="number"/><col class="filename"/><template v-if="viewMode==='details'"><col/><col/><col/></template></colgroup>
    <thead><tr><th></th><th v-for="[field,label] in (viewMode==='simple'?columns.slice(0,1):columns)" :key="field" :aria-sort="sort===field?'ascending':undefined"><button class="sort-heading" :class="{active:sort===field}" :title="label+' 오름차순'" :aria-label="label+' 오름차순'" @click="changeSort(field)">{{label}}</button></th></tr></thead>
    <tbody><tr v-if="offset" class="virtual-spacer" aria-hidden="true"><td :colspan="viewMode==='simple'?2:5" :style="{height:offset*rowHeight+'px'}"/></tr>
     <tr v-for="(track,i) in tracks" :key="track.id" :data-track-id="track.id" :aria-selected="selected.has(track.id)" :tabindex="focused===track.id||(!focused&&i===0)?0:-1" @focus="focused=track.id" @pointerdown="pointerDown($event,track)" @keydown="rowKey($event,track)" @click="clickRow(track,$event)" @dblclick="!$event.ctrlKey&&playRow(track)" @contextmenu.prevent="openMenu($event,track)">
      <td class="index"><span class="row-marker" aria-hidden="true"><PlayingMark v-if="currentTrack?.id===track.id" :playing="isPlaying"/><template v-else>{{focused===track.id?'>':''}}</template></span>{{offset+i+1}}</td>
      <td><div class="file-value"><SearchHighlight :text="track.fileName" :query="query"/><button v-if="track.conflict" class="conflict" title="파일 변경값을 사용해 충돌 해결" @click.stop="useFile(track)">충돌</button><span v-else-if="track.readError" class="warning" :title="track.readError"> !</span></div></td>
      <template v-if="viewMode==='details'"><td><SearchHighlight :text="track.metadata.title" :query="query"/></td><td><SearchHighlight :text="track.metadata.artist||'—'" :query="query"/></td><td><SearchHighlight :text="track.metadata.album||'—'" :query="query"/></td></template>
     </tr>
     <tr v-if="remaining" class="virtual-spacer" aria-hidden="true"><td :colspan="viewMode==='simple'?2:5" :style="{height:remaining*rowHeight+'px'}"/></tr>
    </tbody>
   </table><div v-if="!index.length" class="no-rows">{{library.phase==='scanning'?'파일 읽는 중':query?'검색 결과 없음':'음악 파일 없음'}}</div>
  </div><ScrollRail fixed-layout :viewport="scrollViewport" :entries="railEntries" :top-inset="rowHeight" :row-height="rowHeight" label="로컬 파일 목록 위치"/></div>
  <InlineMetadataEditor v-if="editMode&&editingId" ref="inlineEditor" :id="editingId" :ids="bulkIds" :file-name="tracks.find(t=>t.id===editingId)?.fileName" @reveal="revealEditor" @close="closeEditor" @navigate="moveEditor" @saved="savedTrack" @play="playRow" @applied="applied"/>
 </section>
 <Teleport to="body"><div v-if="menu" class="row-menu" role="menu" aria-label="곡 기능" :style="{left:menu.x+'px',top:menu.y+'px'}" @pointerdown.stop @contextmenu.prevent @keydown="menuKey">
  <button role="menuitem" @click="toggleMetadata(menu.track);closeMenu()">{{editMode?'메타데이터 닫기':selected.size>1?'메타데이터 편집 · '+selected.size+'곡':'메타데이터 열기'}}<small>F2</small></button><hr/>
  <button role="menuitem" :disabled="selected.size>1" @click="quick(menu.track,'like');closeMenu()">{{likedIds.has(menu.track.id)?'좋아요 해제':'좋아요'}}</button>
  <button role="menuitem" :disabled="selected.size>1" @click="quick(menu.track,'reveal');closeMenu()">파일 탐색기에서 열기</button>
  <button role="menuitem" :disabled="selected.size>1||!menu.track.metadata.sourceUrl" @click="quick(menu.track,'open');closeMenu()">원본 링크 열기</button>
  <button role="menuitem" :disabled="selected.size>1||!menu.track.metadata.sourceUrl" @click="quick(menu.track,'copy');closeMenu()">원본 링크 복사</button><hr/><button class="trash" role="menuitem" @click="requestTrash">삭제<small>Delete</small></button>
 </div></Teleport>
 <ConfirmAction v-if="confirmTrash" title="로컬 파일 삭제" :busy="trashing" @cancel="confirmTrash=false" @confirm="trashSelected">{{trashIds.length}}곡을 휴지통으로 이동할까요?</ConfirmAction>
</template>
<style scoped>
.files:focus{outline:none}.files { height: 100%; min-height: 0; display: flex; flex-direction: column; }
.empty { display: grid; place-items: center; flex: 1; }.empty button { height:28px;line-height:var(--line-height-body);padding: 0 12px; border: 1px solid var(--color-border); background: var(--color-surface); color: var(--color-text); }
.table-area{position:relative;flex:1;min-height:0;overflow:hidden}.table-scroll{height:100%;overflow:auto;scrollbar-width:none}.table-scroll::-webkit-scrollbar{width:0;height:6px}.table-scroll::-webkit-scrollbar-thumb{background:var(--color-border)}.table-scroll::-webkit-scrollbar-track{background:transparent}
table { width: 100%; min-width: 640px; table-layout: fixed; border-collapse: collapse; }
.number { width: 52px; }.filename { width: 26%; }
th { position: sticky; top: 0; z-index: 1; background: var(--color-background); border-bottom:0;box-shadow:inset 0 -1px var(--color-border);text-align:left;font-weight:600; }
th, td { height: var(--row-height); padding: 0 8px; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
.index { position:relative;color: var(--color-muted); text-align: right; }
tr:hover { background: var(--palette-subtle); }tr[aria-selected="true"] { background: var(--color-selected); }
.conflict { margin-left: 6px; border: 0; background: transparent; color: var(--color-warning); }.warning { color: var(--color-warning); }
.no-rows { padding: 24px; color: var(--color-muted); font-size:var(--font-size-body); }
.pagination { display: flex; justify-content: center; align-items: center; gap: 16px; height: 32px; flex-shrink: 0; border-top: 1px solid var(--color-border); }
.pagination button { border: 0; background: transparent; color: var(--color-text); }.pagination button:disabled { color: var(--color-disabled); }

.row-marker{position:absolute;left:6px;top:50%;transform:translateY(-50%);color:var(--color-accent);font-size:var(--font-size-small)}table.simple{min-width:0}table.simple .filename{width:auto}.file-value{display:flex;align-items:center;gap:4px;min-width:0}.file-value>span:first-child{flex:1;min-width:0;overflow:hidden;text-overflow:ellipsis}.file-value .conflict{flex-shrink:0}td:last-child,th:last-child{padding-right:40px}tr:focus-visible{outline:none}
.row-menu{position:fixed;z-index:90;width:216px;padding:4px;border:1px solid var(--color-border);background:var(--color-surface)}.row-menu button{display:flex;align-items:center;justify-content:space-between;width:100%;height:28px;padding:0 8px;border:0;background:transparent;color:var(--color-text);text-align:left;font-size:var(--font-size-small)}.row-menu button:hover:not(:disabled),.row-menu button:focus-visible{background:var(--palette-subtle)}.row-menu button:disabled,.row-menu small{color:var(--color-disabled)}.row-menu hr{border:0;border-top:1px solid var(--color-border);margin:4px 0}.inline-filename{border:0;background:transparent;color:var(--color-text);text-align:left;padding:0;font:inherit;overflow:hidden;text-overflow:ellipsis;white-space:nowrap;min-width:0}.file-value{position:relative}.file-value:has(.file-name-input)>span{visibility:hidden}.filename-hint{display:grid;place-items:center;font:inherit;font-size:var(--font-size-small);line-height:12px;width:14px;height:14px;background:var(--color-text);color:var(--color-surface)}.file-value:has(input){height:calc(var(--row-height) - 2px)}.virtual-spacer td{padding:0;border:0;line-height:0}.virtual-spacer:hover{background:transparent}.sort-heading{display:flex;align-items:center;gap:4px;width:100%;height:100%;padding:0;border:0;background:transparent;color:inherit;font:inherit;text-align:left;cursor:pointer}.sort-heading:hover{color:var(--color-accent)}.sort-heading.active{color:var(--color-accent)}.table-scroll:has(tr[aria-selected="true"]){user-select:none}.row-menu .trash{color:var(--color-danger)}.row-menu .trash:hover{background:var(--color-danger);color:var(--palette-white)}</style>
