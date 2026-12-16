<!-- 새 버전이 있을 때만 타이틀바에 나타나는 단일 업데이트 동작. -->
<script setup lang="ts">
import {computed} from 'vue';
import {update,installUpdate,updating,updateLabel} from '../../composables/useUpdates';
const visible=computed(()=>update.value.enabled&&!!update.value.latest);
const tooltip=computed(()=>`${update.value.current} → ${update.value.latest}\n${update.value.notes||'업데이트 설치 후 다시 시작'}`);
</script>
<template><button v-if="visible" class="app-update" :disabled="updating" :title="tooltip" :aria-label="updateLabel" @click="installUpdate"><svg v-if="!updating" width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.5" aria-hidden="true"><path d="M12 3v12m-5-5 5 5 5-5M4 16v5h16v-5"/></svg><span>{{updateLabel}}</span></button></template>
<style scoped>.app-update{display:flex;align-items:center;gap:6px;width:auto!important;min-width:84px;height:40px;max-width:150px;padding:0 8px!important;color:var(--color-accent)!important;font-size:var(--font-size-small);white-space:nowrap}.app-update:hover{background:var(--palette-subtle)!important}.app-update:disabled{color:var(--color-muted)!important}</style>
