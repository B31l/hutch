/** 웹 개발 서버와 Vue 변환 설정. 포트를 고정해 중복 실행을 감지한다. */
import { defineConfig } from "vite";
import vue from "@vitejs/plugin-vue";

export default defineConfig({
  plugins: [vue()],
  clearScreen: false,
  server: {
    host: "127.0.0.1",
    port: 1435,
    strictPort: true,
    watch: { ignored: ["**/src-tauri/**"] },
  },
});
