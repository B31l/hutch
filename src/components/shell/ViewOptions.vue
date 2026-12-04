<!-- 하단 키보드 안내와 같은 위계의 작은 목록 옵션. -->
<script setup lang="ts">
import Icon from '../shared/Icon.vue';
import {viewMode} from '../../composables/useViewOptions';
</script>
<template><div class="view-options" role="group" aria-label="목록 표시 설정"><button aria-label="간단히 보기" title="간단히 보기 · Alt+1" :aria-pressed="viewMode==='simple'" @click="viewMode='simple'"><Icon name="simple" :size="13"/></button><button aria-label="자세히 보기" title="자세히 보기 · Alt+2" :aria-pressed="viewMode==='details'" @click="viewMode='details'"><Icon name="details" :size="13"/></button></div></template>
<style scoped>.view-options{display:flex;align-items:center;margin-left:auto;gap:0;height:21px}.view-options button{display:grid;place-items:center;width:22px;height:20px;border:0;background:transparent;color:var(--color-muted);padding:0}.view-options button:hover,.view-options button[aria-pressed="true"]{background:var(--palette-subtle);color:var(--color-text)}</style>
