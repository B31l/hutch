<!-- 일시 알림은 타이틀바 아래에 겹쳐 표시하며 입력과 레이아웃을 방해하지 않는다. -->
<script setup lang="ts">
import { toasts } from "../../composables/useNotifications";
</script>
<template><aside class="toasts" aria-live="polite"><TransitionGroup name="notice"><div v-for="toast in toasts" :key="toast.id" :class="['toast', toast.level]">{{ toast.message }}</div></TransitionGroup></aside></template>
<style scoped>
.toasts{position:fixed;z-index:100;top:40px;left:50%;transform:translateX(-50%);width:max-content;max-width:calc(100vw - 32px);pointer-events:none}
.toast{max-width:100%;overflow:hidden;text-overflow:ellipsis;white-space:nowrap;border:1px solid var(--color-border);border-left:3px solid var(--color-success);padding:6px 12px;background:var(--color-surface);color:var(--color-text);font-size:var(--font-size-small);line-height:var(--line-height-small)}
.warning{border-left-color:var(--color-warning)}.error{border-left-color:var(--color-danger)}
.notice-enter-active,.notice-leave-active{transition:opacity 120ms,transform 120ms}.notice-enter-from,.notice-leave-to{opacity:0;transform:translateY(-4px)}.notice-leave-active{position:absolute;top:0;left:0}
@media(prefers-reduced-motion:reduce){.notice-enter-active,.notice-leave-active{transition:none}}
</style>
