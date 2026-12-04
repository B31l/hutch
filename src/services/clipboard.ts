/** OS 클립보드를 사용해 WebView의 웹 클립보드 권한 팝업을 요청하지 않는다. */
import {invoke} from '@tauri-apps/api/core';
// 공식 플러그인 명령을 직접 호출하여 불필요한 JS 패키지 의존성을 늘리지 않는다.
const readImage=async()=>new NativeImage(await invoke<number>('plugin:clipboard-manager|read_image'));
const writeImage=(image:NativeImage)=>invoke('plugin:clipboard-manager|write_image',{image:image.rid});
const writeText=(text:string)=>invoke<void>('plugin:clipboard-manager|write_text',{text});
import {Image as NativeImage} from '@tauri-apps/api/image';
export const copyText=writeText;
export async function pasteImage(){const image=await readImage();try{const {width,height}=await image.size();if(width*height>16_000_000)throw new Error('이미지가 너무 큽니다.');const bytes=await image.rgba();const canvas=document.createElement('canvas');canvas.width=width;canvas.height=height;canvas.getContext('2d')!.putImageData(new ImageData(new Uint8ClampedArray(bytes),width,height),0,0);return canvas.toDataURL('image/png');}finally{await image.close();}}
export async function copyImage(url:string){const image=new Image();image.src=url;await image.decode();if(image.naturalWidth*image.naturalHeight>16_000_000)throw new Error('이미지가 너무 큽니다.');const canvas=document.createElement('canvas');canvas.width=image.naturalWidth;canvas.height=image.naturalHeight;const ctx=canvas.getContext('2d')!;ctx.drawImage(image,0,0);const native=await NativeImage.new(new Uint8Array(ctx.getImageData(0,0,canvas.width,canvas.height).data),canvas.width,canvas.height);try{await writeImage(native);}finally{await native.close();}}
