/** 선택한 로컬 파일·폴더 접근과 오디오·커버 URL 변환의 공통 진입점. */
import { convertFileSrc } from "@tauri-apps/api/core";
import { open } from "@tauri-apps/plugin-dialog";
import { stat } from "@tauri-apps/plugin-fs";

// 선택한 범위만 Tauri의 파일 읽기·asset 프로토콜에 허용된다.
export function selectMusicFolder() {
  return open({ directory: true, recursive: true, multiple: false, title: "음악 폴더 선택" });
}

export function selectMusicFile() {
  return open({ multiple: false, title: "음악 파일 선택", filters: [
    { name: "음악", extensions: ["mp3", "flac", "m4a", "aac", "ogg", "opus", "wav"] },
  ] });
}

// 파일 크기·수정 시각 등 파일시스템 정보다. ID3 태그 분석은 별도 구현한다.
export const readFileInformation = stat;
export const localMediaUrl = convertFileSrc;
