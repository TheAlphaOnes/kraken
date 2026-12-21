<script setup lang="ts">
import { shallowRef } from "vue";
import { Archive } from "reicon-vue";
import { shortcutLabel } from "../../lib/platform";
import IconButton from "../../ui/IconButton.vue";
import { useSidebarStore } from "../sidebar-store";
import { SETTINGS_VIEW, type ViewId } from "../views";

const activeView = defineModel<ViewId>("activeView", { required: true });
const sidebar = useSidebarStore();

/** Where a second press goes back to. */
const previousView = shallowRef<ViewId>("agent");

function toggleSettings() {
  if (activeView.value === "settings") {
    activeView.value = previousView.value;
    return;
  }
  previousView.value = activeView.value;
  activeView.value = "settings";
}
</script>

<template>
  <nav class="footer" aria-label="App">
    <IconButton
      :icon="SETTINGS_VIEW.icon"
      :label="SETTINGS_VIEW.label"
      :shortcut="shortcutLabel(',')"
      :selected="activeView === 'settings'"
      :aria-current="activeView === 'settings' ? 'page' : undefined"
      @click="toggleSettings"
    />
    <IconButton
      :icon="Archive"
      label="Archived sessions"
      :selected="sidebar.showArchived"
      @click="sidebar.showArchived = !sidebar.showArchived"
    />
  </nav>
</template>

<style scoped>
.footer {
  display: flex;
  align-items: center;
  gap: var(--space-1);
}
</style>
