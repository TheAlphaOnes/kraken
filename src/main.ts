import { createPinia } from "pinia";
import { createApp } from "vue";
import App from "./app/App.vue";
import { showWindow } from "./app/shell/window-controls";
import { useDraftStore } from "./features/chat/composer/draft-store";
import { useThemesStore } from "./features/themes/themes-store";
import { watchLeaving } from "./lib/leaving";
import { useSettingsStore } from "./lib/settings";
import { markScrolling } from "./lib/scrolling";
import { hideSystemMenu } from "./lib/system-menu";
import "./styles/fonts.css";
import "./styles/tokens.css";
import "./styles/base.css";

const app = createApp(App).use(createPinia());

// Painted before the first view shows.
useThemesStore().start();
useSettingsStore();
markScrolling();
hideSystemMenu();
watchLeaving();
// The message box takes its text when it is made.
void useDraftStore()
  .load()
  .then(() => {
    app.mount("#app");
    showWindow();
  });
