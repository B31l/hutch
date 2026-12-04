/** 공통 스타일·브라우저 동작을 설정하고 앱을 시작한다. */
import { createApp } from "vue";
import "./composables/useAccent";
import {scrollFade} from "./directives/scrollFade";
import App from "./App.vue";
import { installBrowserDefaults } from "./services/browserDefaults";
import "./styles/index.css";

import {installEditActionGate} from "./services/editActionGate";
const removeEditGate=installEditActionGate();
if(import.meta.hot)import.meta.hot.dispose(removeEditGate);
const removeBrowserDefaults = installBrowserDefaults();
if (import.meta.hot) import.meta.hot.dispose(removeBrowserDefaults);
const editor = new URLSearchParams(location.search).has("editor");
if(editor){
  void import("./components/editor/MetadataEditor.vue").then(({default: Editor}) => createApp(Editor).mount("#app"));
} else createApp(App).directive("scroll-fade",scrollFade).mount("#app");
