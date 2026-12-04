/** 대기열에서도 메인 목록의 동일한 인라인 편집기로 진입한다. */
import {shallowRef} from 'vue';
import type {Track} from './useLibrary';
import {activePage} from './useWorkspace';
export const inlineEditRequest=shallowRef<Track|null>(null);
export function requestInlineEdit(track:Track){inlineEditRequest.value=track;activePage.value='files';}

/** 재생바는 편집 모드를 바꾸지 않고 현재 곡의 목록 위치로 이동한다. */
export const trackFocusRequest=shallowRef<Track|null>(null);
export function requestTrackFocus(track:Track){trackFocusRequest.value=track;activePage.value='files';}
