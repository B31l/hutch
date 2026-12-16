<!-- 음악 폴더 연결과 강조색을 관리하는 설정 페이지. -->
<script setup lang="ts">
import UpdateSettings from '../components/settings/UpdateSettings.vue';
import PlayerSettings from '../components/settings/PlayerSettings.vue';
import DownloadSettings from '../components/settings/DownloadSettings.vue';
import ScrollRail from '../components/shared/ScrollRail.vue';
import { ref } from "vue";
import { isTauri } from "@tauri-apps/api/core";
import { selectMusicFolder } from "../backend/localFiles";
import { activePage, connectionSection } from "../composables/useWorkspace";
import { connectFolder, library } from "../composables/useLibrary";
import {accent,accents} from "../composables/useAccent";
import { notify } from "../composables/useNotifications";
const folderBusy = ref(false),settingsViewport=ref<HTMLElement|null>(null);
async function chooseFolder() {
  if (!isTauri() || folderBusy.value) return;
  folderBusy.value = true;
  try { const path = await selectMusicFolder(); if (path) { await connectFolder(path); activePage.value = "files"; } }
  catch (error) { notify(String(error), "error"); }
  finally { folderBusy.value = false; }
}
async function unlinkFolder() { try { await connectFolder(null); } catch (error) { notify(String(error), "error"); } }
</script>
<template>
  <section class="connections" aria-label="환경설정">
    <nav aria-label="설정 분류"><h2>환경설정</h2><button :aria-current="connectionSection==='updates'?'page':undefined" @click="connectionSection='updates'">업데이트</button><button :aria-current="connectionSection==='files'?'page':undefined" @click="connectionSection='files'">로컬 파일</button><button :aria-current="connectionSection==='appearance'?'page':undefined" @click="connectionSection='appearance'">모양</button><button :aria-current="connectionSection==='downloads'?'page':undefined" @click="connectionSection='downloads'">다운로드</button><button :aria-current="connectionSection==='player'?'page':undefined" @click="connectionSection='player'">재생바</button></nav>
    <div class="settings-content"><main ref="settingsViewport">
      <template v-if="connectionSection === 'files'">
        <h1>로컬 파일 연동</h1>
        <dl><dt>음악 폴더</dt><dd>{{ library.root || '—' }}</dd><dt>동기화</dt><dd>자동</dd><dt>등록된 음악</dt><dd>{{ library.total }}곡</dd><dt>파일 누락</dt><dd>{{ library.missing }}곡</dd></dl>
        <div class="actions"><button :disabled="!isTauri() || folderBusy" @click="chooseFolder">{{ folderBusy ? '폴더 선택 중' : library.root ? '폴더 변경' : '폴더 연결' }}</button><button v-if="library.root" :disabled="folderBusy" @click="unlinkFolder">연결 해제</button></div>
      </template>
      <UpdateSettings v-else-if="connectionSection==='updates'"/><PlayerSettings v-else-if="connectionSection==='player'"/><DownloadSettings v-else-if="connectionSection==='downloads'"/><template v-else><h1>강조색</h1><div class="accents" role="group" aria-label="강조색 선택"><button v-for="item in accents" :key="item.id" :aria-pressed="accent===item.id" @click="accent=item.id"><span class="swatch" :data-accent="item.id"/>{{item.name}}<span class="selected">{{accent===item.id?'✓':''}}</span></button></div></template>
    </main><ScrollRail fixed-layout :viewport="settingsViewport" label="설정 내용 위치"/></div>
  </section>
</template>
<style scoped>
.connections { display: grid; grid-template-columns: 152px minmax(0, 1fr); height: 100%; min-height: 0; }
nav { padding: 16px 8px; border-right: 1px solid var(--color-border); }
h2 { margin: 0 8px 12px; font-size: var(--font-size-body); font-weight: 700; }
nav button { display: block; width: 100%; height:28px; line-height:var(--line-height-body); padding: 0 8px; white-space:nowrap;overflow:hidden;text-overflow:ellipsis; border: 0; background: transparent; color: var(--color-muted); text-align: left; }
nav button[aria-current="page"] { background: var(--palette-subtle); color: var(--color-text); }
main { height:100%;padding:16px 44px 16px 16px;overflow:auto;scrollbar-width:none; }.settings-content{position:relative;min-width:0;min-height:0;overflow:hidden}main::-webkit-scrollbar{display:none}
h1 { line-height:var(--line-height-heading);font-size: var(--font-size-section); margin: 0 0 16px; }
dl { display: grid; grid-template-columns: 104px minmax(0, 1fr); gap: 8px; margin: 0 0 16px; line-height: 20px; }
dt { color: var(--color-muted); }dd { margin: 0; overflow-wrap: anywhere; }
.actions { display: flex; gap: 8px; flex-wrap: wrap; }
.actions button, .developer button { height: 28px; line-height:var(--line-height-body);padding: 0 12px; border: 1px solid var(--color-border); background: var(--color-surface); color: var(--color-text); }
.actions button:first-child:not(:disabled) { background: var(--color-accent); color: var(--color-on-accent); border-color: var(--color-accent); }
button:disabled { color: var(--color-disabled); }
.muted { color: var(--color-muted); margin: 16px 0; }.error { color: var(--color-danger); line-height: 20px; }
.developer { margin-top: 24px; border-top: 1px solid var(--color-border); padding-top: 16px; line-height: 24px; }
.developer li { padding-left: 4px; margin-bottom: 8px; }code { font: inherit; overflow-wrap: anywhere; }
@media (max-width: 600px) { .connections { grid-template-columns: 128px minmax(0, 1fr); }main { padding: 16px; }dl { grid-template-columns: 1fr; gap: 4px; }dd { margin-bottom: 12px; } }
.accents{display:grid;gap:4px;max-width:320px}.accents button{height:32px;display:flex;align-items:center;gap:12px;border:1px solid var(--color-border);padding:0 12px;background:var(--color-surface);color:var(--color-text);text-align:left}.accents button[aria-pressed="true"],.accents button:hover{background:var(--palette-subtle)}.swatch{width:12px;height:12px;background:var(--palette-blue)}.selected{margin-left:auto;color:var(--color-accent)}</style>
