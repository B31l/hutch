<!-- 대기열·앨범·아티스트가 공유하는 암전과 재생 막대. 정지 상태는 같은 막대의 애니메이션만 멈춘다. -->
<script setup lang="ts">
import PlayingMark from './PlayingMark.vue';
defineProps<{playing:boolean}>();
</script>
<template><span class="playing-overlay"><PlayingMark :playing="playing"/></span></template>
<style scoped>.playing-overlay{position:absolute;inset:0;display:grid;place-items:center;background:var(--color-cover-scrim);pointer-events:none}.playing-overlay :deep(.playing-mark){color:var(--palette-white)}</style>
