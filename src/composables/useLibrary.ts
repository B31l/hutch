/** Rust 감시 서비스의 상태만 구독한다. 음악 읽기·DB 반영은 백그라운드에서 수행된다. */
import { ref } from "vue";
import { invoke, isTauri } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { notify } from "./useNotifications";
export interface LibraryStatus { root: string | null; phase: string; total: number; missing: number; conflicts: number; pending: number; changed: number; lastSync: number; message: string; }
export interface Metadata { title: string; sourceUrl?: string; artist: string; artists?: string[]; albumArtists?: string[]; album: string; albumArtist: string; year: number | null; trackNumber: number | null; description: string; durationMs: number; }
export interface Track { id: string; path: string; fileName: string; metadata: Metadata; conflict: boolean; readError: string | null; }
export const library = ref<LibraryStatus>({ root: null, phase: "idle", total: 0, missing: 0, conflicts: 0, pending: 0, changed: 0, lastSync: 0, message: "" });
export const libraryRevision = ref(0);
export async function initializeLibrary() {
  if (!isTauri()) return () => {};
  const stop = await listen<LibraryStatus>("hutch-library-changed", event => {
    library.value = event.payload;
    if (event.payload.phase === "idle" && event.payload.changed > 0) {
      libraryRevision.value++;
      if (!event.payload.pending) notify(`로컬 파일 변경 ${event.payload.changed}개 반영`);
    }
    if (event.payload.phase === "offline") notify(event.payload.message, "warning");
  });
  library.value = await invoke<LibraryStatus>("library_status");
  return stop;
}
export async function connectFolder(path: string | null) {
  library.value = await invoke<LibraryStatus>("library_set_folder", { path });
  libraryRevision.value++;
}
export function readTracks(offset = 0, query = "", kind = "all") {
  return invoke<Track[]>("library_tracks", { offset, query, kind });
}
export async function acceptFile(id: string) {
  await invoke("library_accept_file", { id }); libraryRevision.value++;
}
