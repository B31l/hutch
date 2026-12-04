/** 강조색만 교체한다. 상태 색은 토큰의 고정 색상을 유지한다. */
import {ref,watch} from 'vue';
export const accents=[{id:'amber',name:'앰버'},{id:'orange',name:'오렌지'},{id:'teal',name:'페트롤'},{id:'slate',name:'슬레이트'},{id:'violet',name:'바이올렛'}] as const;
function valid(v:string|null){return accents.some(a=>a.id===v)?v!:'violet';}
export const accent=ref(valid(localStorage.getItem('hutch-accent')));
function apply(){document.documentElement.dataset.accent=accent.value;}
apply();watch(accent,()=>{apply();localStorage.setItem('hutch-accent',accent.value);});
window.addEventListener('storage',e=>{if(e.key==='hutch-accent')accent.value=valid(e.newValue);});
