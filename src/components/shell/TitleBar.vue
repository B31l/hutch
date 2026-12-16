<!-- 앱 제목·통합 입력창·Windows 창 조작. 메인 기능과 분리해 항상 표시한다. -->
<script setup lang="ts">
import {invoke,isTauri} from '@tauri-apps/api/core';
import {getCurrentWindow} from '@tauri-apps/api/window';
import {notify} from '../../composables/useNotifications';
async function minimize(){try{await invoke('player_window_show');}catch(e){notify(String(e),'error');}}
import UpdateButton from './UpdateButton.vue';
import CommandInput from './CommandInput.vue';
const development=import.meta.env.DEV;
const appWindow=isTauri()?getCurrentWindow():null;
</script>

<template>
  <header class="titlebar" data-tauri-drag-region>
    <strong class="brand" data-tauri-drag-region>
      HUTCH<span v-if="development" class="development" data-tauri-drag-region>· DEV</span>
    </strong>
    <CommandInput/>
    <div class="window-controls"><UpdateButton/>
      <button type="button" aria-label="최소화" title="최소화" :disabled="!appWindow" @click="minimize">
        <svg width="12" height="12" viewBox="0 0 12 12" aria-hidden="true"><path d="M1 6h10"/></svg>
      </button>
      <button type="button" class="close" aria-label="닫기" title="닫기" :disabled="!appWindow" @click="appWindow?.close()">
        <svg width="12" height="12" viewBox="0 0 12 12" aria-hidden="true"><path d="m1.5 1.5 9 9m0-9-9 9"/></svg>
      </button>
    </div>
  </header>
</template>

<style scoped>
/* 40px 바 안에서 입력창·문자·창 버튼의 중심 Y좌표를 20px로 맞춘다. */
.titlebar {
  position: relative;
  display: grid;
  grid-template-columns: minmax(136px, 1fr) minmax(0, 300px) minmax(136px, 1fr);
  align-items: center;
  flex: 0 0 40px;
  height: 40px;
  line-height: 20px;
  background: var(--color-background);
  user-select: none;
}
.titlebar::after {
  content: "";
  position: absolute;
  right: 0;
  bottom: 0;
  left: 0;
  height: 1px;
  background: var(--color-border-strong);
  pointer-events: none;
}
.brand {
  justify-self: start;
  display: flex;
  align-items: center;
  gap: 4px;
  margin-left: 12px;
  white-space: nowrap;
  font-size: var(--font-size-brand);
  font-weight: 700;
}
.development {
  color: var(--color-muted);
  font-weight: 400;
}
.window-controls {
  display: flex;
  justify-self: end;
  height: 40px;
}
.window-controls button {
  position: relative;
  display: grid;
  place-items: center;
  width: 40px;
  padding: 0;
  border: 0;
  background: transparent;
  color: var(--color-text);
}
.window-controls button svg { fill: none; stroke: currentColor; stroke-width: 1; }
.window-controls button:hover:not(:disabled) {
  background: var(--color-text);
  color: var(--color-surface);
}
.window-controls button:focus-visible {
  outline: 2px solid var(--color-accent);
  outline-offset: -3px;
}
.window-controls .close:hover:not(:disabled) {
  background: var(--color-danger);
  color: var(--color-surface);
}
.window-controls button:disabled { color: var(--color-muted); }
@media (max-width: 560px) {
  .titlebar { grid-template-columns: minmax(112px, 1fr) minmax(0, 240px) minmax(80px, 1fr); }
  .window-controls button { width: 32px; }
}
</style>
