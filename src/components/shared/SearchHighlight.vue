<!-- 검색어는 HTML로 해석하지 않고 텍스트 조각으로만 강조한다. 배치·글꼴은 부모를 따른다. -->
<script setup lang="ts">
import {computed} from 'vue';
const props=defineProps<{text:string;query:string}>();
const parts=computed(()=>{const term=props.query.trim();if(!term)return [{text:props.text,match:false}];const pattern=new RegExp(term.replace(/[.*+?^${}()|[\]\\]/g,'\\$&'),'giu');const out:{text:string;match:boolean}[]=[];let end=0;for(const match of props.text.matchAll(pattern)){const start=match.index!;if(start>end)out.push({text:props.text.slice(end,start),match:false});out.push({text:match[0],match:true});end=start+match[0].length;}if(end<props.text.length)out.push({text:props.text.slice(end),match:false});return out;});
</script>
<template><span><template v-for="(part,i) in parts" :key="i"><mark v-if="part.match">{{part.text}}</mark><template v-else>{{part.text}}</template></template></span></template>
<style scoped>mark{padding:0;background:var(--color-search-match);color:inherit;font:inherit}</style>
