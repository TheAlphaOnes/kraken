import { createPinia } from "pinia";
import { createApp } from "vue";
import App from "./app/App.vue";
import { showWindow } from "./app/shell/window-controls";
import { useDraftStore } from "./features/chat/composer/draft-store";
import { useThemesStore } from "./features/themes/themes-store";
import { watchLeaving } from "./lib/leaving";
import { reportComponentError } from "./lib/reports";
import { useSettingsStore } from "./lib/settings";
import { markScrolling } from "./lib/scrolling";
import { hideSystemMenu } from "./lib/system-menu";
import "./styles/fonts.css";
import "./styles/tokens.css";
import "./styles/base.css";

const app = createApp(App).use(createPinia());
app.config.errorHandler = (error, _component, place) => reportComponentError(error, place);

// Painted before the first view shows.
useThemesStore().start();
const scaled = useSettingsStore().applyScale();
markScrolling();
hideSystemMenu();
watchLeaving();
// The message box takes its text when it is made.
void Promise.all([useDraftStore().load(), scaled]).then(() => {
  app.mount("#app");
  showWindow();
});
