/** 상단 자동 알림과 NAV에서 확인하는 알림 기록. */
import { ref } from "vue";
export interface Notice { id: number; level: "success" | "warning" | "error"; message: string; }
export const notices = ref<Notice[]>([]);
export const toasts = ref<Notice[]>([]);
let nextId = 0;
export function notify(message: string, level: Notice["level"] = "success") {
  if (notices.value[0]?.message === message) return;
  const notice = { id: ++nextId, message, level };
  notices.value = [notice, ...notices.value].slice(0, 100);
  toasts.value = [notice];
  setTimeout(() => { toasts.value = toasts.value.filter(item => item.id !== notice.id); }, 2000);
}
