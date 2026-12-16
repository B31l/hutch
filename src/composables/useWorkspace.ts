/** 로컬 목록·설정 이동과 검색어를 공유한다. */
import {ref} from 'vue';
export const activePage=ref<'files'|'settings'|'history'|'albums'|'artists'|'downloads'>('files');
export const libraryView=ref<'all'|'recent'|'liked'>('all');
export const connectionSection=ref<'files'|'appearance'|'downloads'|'player'|'updates'>('files');
export const query=ref('');
export function showConnections(section:'files'|'appearance'|'downloads'|'player'|'updates'){connectionSection.value=section;activePage.value='settings';}
export function showLibrary(kind:'all'|'recent'|'liked'){libraryView.value=kind;activePage.value='files';}

/** 현재 목록의 선택 개수를 상태줄에 표시한다. */
export const selectionCount=ref(0);

/** 앨범·아티스트 목록 수를 공통 상태줄에서 표시한다. */
export const entityCount=ref(0);

export const entityTarget=ref<{kind:'album'|'artist';key:string}|null>(null);

/** 검색 입력에서 벗어날 때 최신 로컬 결과 행으로 키보드 포커스를 전달한다. */
export const localListFocus=ref({serial:0,id:''});
export function focusLocalList(id=''){localListFocus.value={serial:localListFocus.value.serial+1,id};}
