/** WebView의 페이지 찾기·저장·인쇄·확대·이동을 막고 앱 검색·입력 단축키는 유지한다. */
export function installBrowserDefaults(){
 const menu=(event:MouseEvent)=>event.preventDefault();
 const key=(event:KeyboardEvent)=>{
  if(event.isComposing||event.key==='F12')return;
  const ctrl=event.ctrlKey||event.metaKey,k=event.key.toLowerCase();
  if(ctrl&&event.shiftKey&&['r','p'].includes(k))return;
  const blocked=['F1','F3','F5','F6','F7','F11'].includes(event.key)||(event.altKey&&['ArrowLeft','ArrowRight'].includes(event.key))||(ctrl&&['f','g','p','s','r','u','l','o','n','t','w','+','=','-','0'].includes(k))||(ctrl&&event.shiftKey&&['i','j','c'].includes(k));
  if(blocked)event.preventDefault();
 };
 const wheel=(event:WheelEvent)=>{if(event.ctrlKey)event.preventDefault();};
 document.addEventListener('contextmenu',menu,true);document.addEventListener('keydown',key,true);document.addEventListener('wheel',wheel,{capture:true,passive:false});
 return()=>{document.removeEventListener('contextmenu',menu,true);document.removeEventListener('keydown',key,true);document.removeEventListener('wheel',wheel,true);};
}
