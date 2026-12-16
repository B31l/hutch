<!-- 페이지와 연동 상태를 연결한다. -->
<script setup lang="ts">
import { computed, defineAsyncComponent, nextTick, onBeforeUnmount, onMounted, ref } from "vue";
import {invoke,isTauri} from "@tauri-apps/api/core";
import {listen} from "@tauri-apps/api/event";
import {compactPlayer,compactAbove,compactTop,compactSpace,compactDown,compactDouble,compactPanel,initializeCompactPlayer} from "./composables/useCompactPlayer";
import {initializeUpdates,updating} from "./composables/useUpdates";
import TitleBar from "./components/shell/TitleBar.vue";
import WorkspaceNav from "./components/shell/WorkspaceNav.vue";
import PlayerBar from "./components/player/PlayerBar.vue";
import ToastHost from "./components/shell/ToastHost.vue";
import { activePage, selectionCount, entityCount } from "./composables/useWorkspace";
import { initializeLibrary, library } from "./composables/useLibrary";
import {initializeFlags} from "./composables/useTrackFlags";
import ViewOptions from "./components/shell/ViewOptions.vue";
import { notify } from "./composables/useNotifications";
import {initializeDownloads,downloadTotals,downloadImportProgress} from "./composables/useDownloads";
const DownloadsView=defineAsyncComponent(()=>import("./views/DownloadsView.vue"));
const FilesView = defineAsyncComponent(() => import("./views/FilesView.vue"));
const EntityView = defineAsyncComponent(() => import("./views/EntityView.vue"));
const HistoryView = defineAsyncComponent(() => import("./views/HistoryView.vue"));
const ConnectionsView = defineAsyncComponent(() => import("./views/ConnectionsView.vue"));
const downloadStatus=computed(()=>downloadImportProgress.value?`이동 ${downloadImportProgress.value.done} / ${downloadImportProgress.value.total}`:`다운로드 ${downloadTotals.value.done} / ${downloadTotals.value.total}${downloadTotals.value.failed?' · 실패 '+downloadTotals.value.failed:''}`);
const locationLabel = computed(() => library.value.root || "연결 안 됨");
const playerBar=ref<InstanceType<typeof PlayerBar>|null>(null);
let disposed = false; const cleanups: (() => void)[] = [];
onMounted(async () => {
  if(isTauri()){
    const stopCompact=await initializeCompactPlayer(()=>playerBar.value?.closePanels());if(disposed)stopCompact();else cleanups.push(stopCompact);
    const stop=await listen<number>('hutch-main-restore',async event=>{
      await nextTick();await new Promise<void>(resolve=>requestAnimationFrame(()=>requestAnimationFrame(()=>resolve())));
      if(!disposed)void invoke('player_window_finish_restore',{token:event.payload}).catch(error=>notify(String(error),'error'));
    });
    if(disposed)stop();else cleanups.push(stop);
  }
  for (const initialize of [initializeLibrary, initializeFlags, initializeDownloads, initializeUpdates]) {
    try { const cleanup = await initialize(); if (disposed) cleanup(); else cleanups.push(cleanup); }
    catch (error) { notify(String(error), "error"); }
  }
});
onBeforeUnmount(() => { disposed = true; cleanups.forEach(cleanup => cleanup()); });
</script>
<template>
  <div class="app" :class="{compact:compactPlayer}" :style="{'--panel-space':compactSpace+'px'}" @pointerdown="compactDown" @dblclick="compactDouble">
    <TitleBar /><div class="workspace-row"><WorkspaceNav />
    <main class="workspace"><FilesView v-if="activePage === 'files'"/><EntityView v-else-if="activePage==='albums'||activePage==='artists'" :kind="activePage==='albums'?'album':'artist'"/><DownloadsView v-else-if="activePage==='downloads'"/><HistoryView v-else-if="activePage==='history'"/><ConnectionsView v-else/></main></div>
    <div class="shortcut-strip"><template v-if="activePage==='files'||activePage==='downloads'"><kbd>↑↓</kbd> 이동 <kbd>Enter</kbd> 재생 <kbd>F2</kbd> 편집 <template v-if="activePage==='files'"><kbd>Alt+1/2</kbd> 보기</template></template><template v-else><kbd>Ctrl F</kbd> 검색</template><ViewOptions v-if="activePage==='files'"/></div>
    <div class="player-slot"><PlayerBar ref="playerBar" :external="compactPlayer" :panel-above="compactAbove" :style="{top:compactPlayer?compactTop+'px':'calc(100% - 88px)'}" @panel="compactPanel"/></div>
    <footer class="status"><span v-if="activePage === 'files'">{{ library.total }}곡<template v-if="selectionCount"> · {{selectionCount}}곡 선택</template></span><span v-else>{{activePage==='downloads'?downloadTotals.blocks+'블록 · '+downloadTotals.total+'곡':activePage==='history'?'이력':activePage==='albums'?entityCount+'개 앨범':activePage==='artists'?entityCount+'명 아티스트':'환경설정'}}</span><small v-if="activePage==='downloads'&&downloadTotals.blocks">현재 블록 1 / {{downloadTotals.blocks}}</small><span v-if="activePage==='downloads'&&downloadTotals.blocks" class="download-status">{{downloadStatus}}<progress :value="downloadImportProgress?.done??downloadTotals.done" :max="(downloadImportProgress?.total??downloadTotals.total)||1" :aria-label="downloadImportProgress?'라이브러리 이동 진행':'전체 다운로드 진행'"/></span><small v-if="activePage === 'files' && library.phase === 'scanning'">동기화 중</small><small v-else-if="activePage === 'files' && library.phase === 'offline'" :title="library.message">폴더 연결 끊김</small><small v-else-if="activePage === 'files' && library.pending">읽기 대기 {{ library.pending }}개</small><span class="location">{{ locationLabel }}</span></footer>
    <ToastHost /><div v-if="updating" class="update-shield" aria-live="polite">{{updating?'업데이트 준비 중':''}}</div>
  </div>
</template>
<style scoped>
.app { position:relative;display: flex; flex-direction: column; height: 100%; }
.workspace-row{display:flex;flex-direction:column;flex:1;min-height:0;min-width:0}.workspace { --scroll-layout-header:72px;--scroll-layout-footer:144px;flex: 1; min-width:0; min-height: 0; background: var(--color-surface); }
.status { display: flex; align-items: center; flex: 0 0 24px; height: 24px; gap: 12px; padding: 0 12px; border-top: 1px solid var(--color-border); color: var(--color-muted); font-size: var(--font-size-small); }
.location { margin-left: auto; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; text-align: right; max-width: 65%; }
.status small { font: inherit; }.download-status{display:flex;align-items:center;gap:8px;white-space:nowrap}.download-status progress{width:80px;height:4px;accent-color:var(--color-accent)}
.shortcut-strip{display:flex;align-items:center;gap:6px;flex:0 0 22px;height:22px;padding:0 12px;border-top:1px solid var(--color-border);color:var(--color-muted);font-size:var(--font-size-small)}.shortcut-strip kbd{font:inherit;color:var(--color-text);margin-left:4px}
.player-slot{flex:0 0 64px;height:64px}.player-slot :deep(.player-bar){position:absolute;left:0;right:0;width:100%}.compact>.titlebar,.compact>.workspace-row,.compact>.shortcut-strip,.compact>.status{visibility:hidden;pointer-events:none}.compact .player-slot :deep(.player-bar){cursor:move;box-shadow:inset 0 0 0 1px var(--color-border)}.compact .player-slot :deep(.time),.compact .player-slot :deep(.seek-wrap),.compact .player-slot :deep(.volume),.compact .player-slot :deep(.queue){cursor:default}.compact .player-slot :deep(.track-info.available){cursor:pointer}
.app::after{content:'';position:absolute;inset:0;border:1px solid var(--color-border);pointer-events:none;z-index:40}.app.compact::after{display:none}
.update-shield{position:absolute;inset:40px 0 0;z-index:120;background:color-mix(in srgb,var(--color-surface) 80%,transparent);display:grid;place-items:center;font-size:var(--font-size-body);color:var(--color-muted)}
</style>
