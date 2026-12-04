/** 보조 목록은 기본 스크롤바를 숨기고 실제로 이동할 수 있는 방향에만 흐림을 표시한다. */
import type {Directive} from 'vue';
const dispose=new WeakMap<HTMLElement,()=>void>();
export const scrollFade:Directive<HTMLElement>={mounted(el){let frame=0;const measure=()=>{frame=0;el.dataset.scrollUp=String(el.scrollTop>1);el.dataset.scrollDown=String(el.scrollTop+el.clientHeight<el.scrollHeight-1);};const schedule=()=>{if(!frame)frame=requestAnimationFrame(measure);};
 el.classList.add('scroll-fade');el.addEventListener('scroll',schedule,{passive:true});el.addEventListener('load',schedule,true);const resize=new ResizeObserver(schedule);resize.observe(el);const mutation=new MutationObserver(schedule);mutation.observe(el,{childList:true,subtree:true,characterData:true});schedule();
 dispose.set(el,()=>{cancelAnimationFrame(frame);resize.disconnect();mutation.disconnect();el.removeEventListener('scroll',schedule);el.removeEventListener('load',schedule,true);});},unmounted(el){dispose.get(el)?.();dispose.delete(el);}};
