<!-- 창 가장자리 간격은 CSS 논리 픽셀로 저장하고 각 모니터 배율에 맞춰 적용한다. -->
<script setup lang="ts">
import {onMounted,ref} from 'vue';
import {invoke} from '@tauri-apps/api/core';
import {notify} from '../../composables/useNotifications';
const gap=ref(24),busy=ref(false);
onMounted(async()=>{try{const p=await invoke<{gap:number}>('player_window_settings',{gap:null});if(p)gap.value=p.gap;}catch(e){notify(String(e),'error');}});
async function save(){if(busy.value)return;busy.value=true;try{const p=await invoke<{gap:number}>('player_window_settings',{gap:Math.round(Math.max(24,Math.min(96,Number(gap.value)||24)))});gap.value=p.gap;}catch(e){notify(String(e),'error');}finally{busy.value=false;}}
</script>
<template><section class="player-settings"><h1>외부 재생바</h1><dl><dt>가장자리 간격</dt><dd><input v-model.number="gap" aria-label="재생바 가장자리 간격" type="number" min="24" max="96" step="1" :disabled="busy" @change="save" @keydown.enter="save"/> px</dd><dt>이동</dt><dd>자유 이동 · 위/아래 좌측·중앙·우측 정렬</dd></dl></section></template>
<style scoped>h1{font-size:var(--font-size-section);margin:0 0 16px}dl{display:grid;grid-template-columns:120px minmax(0,1fr);gap:8px;margin:0}dt{color:var(--color-muted)}dd{margin:0}input{width:72px;height:24px;padding:0 8px;border:1px solid var(--color-border);background:var(--color-surface);color:var(--color-text);font:inherit}</style>
