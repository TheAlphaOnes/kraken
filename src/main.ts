import { createPinia } from "pinia";
import { createApp } from "vue";
import App from "./app/App.vue";
import { useThemesStore } from "./features/themes/themes-store";
import { useSettingsStore } from "./lib/settings";
import { markScrolling } from "./lib/scrolling";
import "./styles/fonts.css";
import "./styles/tokens.css";
import "./styles/base.css";

const app = createApp(App).use(createPinia());

// Painted before the first view shows.
useThemesStore().start();
useSettingsStore();
markScrolling();
app.mount("#app");
