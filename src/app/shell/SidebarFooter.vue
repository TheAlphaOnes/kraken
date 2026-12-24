<script setup lang="ts">
import { shallowRef } from "vue";
import { Archive } from "reicon-vue";
import { shortcutLabel } from "../../lib/platform";
import IconButton from "../../ui/IconButton.vue";
import { useSidebarStore } from "../sidebar-store";
import { SETTINGS_VIEW, USAGE_VIEW, type ViewId } from "../views";

const activeView = defineModel<ViewId>("activeView", { required: true });
const sidebar = useSidebarStore();

/** Where a second press goes back to. */
const previousView = shallowRef<ViewId>("agent");

const isOwn = (view: ViewId) => view === "settings" || view === "usage";

function toggle(view: ViewId) {
  if (activeView.value === view) {
    activeView.value = previousView.value;
    return;
  }
  if (!isOwn(activeView.value)) previousView.value = activeView.value;
  activeView.value = view;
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
      @click="toggle('settings')"
    />
    <IconButton
      :icon="USAGE_VIEW.icon"
      :label="USAGE_VIEW.label"
      :selected="activeView === 'usage'"
      :aria-current="activeView === 'usage' ? 'page' : undefined"
      @click="toggle('usage')"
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
