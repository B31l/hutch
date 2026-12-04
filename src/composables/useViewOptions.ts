/** 목록은 촘촘한 24px 행을 사용한다. 간단히/자세히 보기만 전환한다. */
import {readonly,ref,watch} from 'vue';
export const viewMode=ref<'simple'|'details'>(localStorage.getItem('hutch-file-view')==='simple'?'simple':'details');
export const rowHeight=readonly(ref(24));
watch(viewMode,value=>localStorage.setItem('hutch-file-view',value));
