<!-- 재생 상태를 작은 세 막대 움직임으로 표시한다. -->
<script setup lang="ts">defineProps<{playing:boolean}>();</script>
<template><span class="playing-mark" :class="{paused:!playing}" aria-hidden="true"><i/><i/><i/></span></template>
<style scoped>.playing-mark{display:flex;align-items:center;justify-content:center;gap:2px;width:14px;height:16px;color:var(--color-accent)}i{display:block;width:2px;height:10px;background:currentColor;animation:level .8s ease-in-out infinite alternate;transform-origin:center}i:nth-child(2){animation-delay:-.5s}i:nth-child(3){animation-delay:-.2s}.paused i{animation-play-state:paused;transform:scaleY(.4)}@keyframes level{from{transform:scaleY(.3)}to{transform:scaleY(1)}}@media(prefers-reduced-motion:reduce){i{animation:none}}</style>
