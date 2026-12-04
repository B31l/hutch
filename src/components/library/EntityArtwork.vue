<!-- 보이는 커버만 읽고 공통 이미지 캐시를 사용한다. 아티스트 이미지는 임의의 앨범 커버로 대체하지 않는다. -->
<script setup lang="ts">
import {computed,onBeforeUnmount,onMounted,ref,watch} from 'vue';
import {libraryRevision} from '../../composables/useLibrary';
import {readCover} from '../../composables/useTrackPreview';
import PlaybackOverlay from '../shared/PlaybackOverlay.vue';
import Icon from '../shared/Icon.vue';
const props=defineProps<{ids:string[];kind:'album'|'artist';name:string;active?:boolean;playing?:boolean}>();
const root=ref<HTMLElement|null>(null),image=ref('');const initial=computed(()=>Array.from(props.name)[0]?.toUpperCase()??'?');let observer:IntersectionObserver|undefined,seen=false,sequence=0;
async function load(){const token=++sequence;image.value='';if(props.kind!=='album')return;for(const id of props.ids){try{const cover=await readCover(id);if(token!==sequence)return;if(cover){image.value=cover;return;}}catch{}}}
watch([()=>props.kind+'\0'+props.ids.join('\0'),libraryRevision],()=>{if(seen)void load();});
onMounted(()=>{observer=new IntersectionObserver(entries=>{if(entries.some(e=>e.isIntersecting)){seen=true;observer?.disconnect();void load();}},{rootMargin:'80px'});if(root.value)observer.observe(root.value);});onBeforeUnmount(()=>{observer?.disconnect();sequence++;});
</script>
<template><span ref="root" class="entity-art" :class="kind"><img v-if="image" :src="image" alt="앨범 커버"/><span v-else-if="kind==='artist'" class="initial">{{initial}}</span><Icon v-else name="music" :size="24"/><PlaybackOverlay v-if="active" :playing="!!playing"/></span></template>
<style scoped>.entity-art{position:relative;display:grid;place-items:center;width:100%;height:100%;min-width:0;overflow:hidden;border:1px solid var(--color-border);background:var(--palette-canvas);color:var(--color-muted)}img{width:100%;height:100%;object-fit:contain}.initial{font-size:var(--font-size-heading);line-height:var(--line-height-heading);font-weight:600}</style>
