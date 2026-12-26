<script setup lang="ts">
import { shallowRef } from "vue";
import { Archive } from "reicon-vue";
import { shortcutLabel } from "../../lib/platform";
import CatPerch from "../../features/pet/CatPerch.vue";
import IconButton from "../../ui/IconButton.vue";
import { useSidebarStore } from "../sidebar-store";
import { GITHUB_VIEW, SETTINGS_VIEW, TOOLBOX_VIEW, USAGE_VIEW, isOwnView, type ViewId } from "../views";

const { isOpen } = defineProps<{ isOpen: boolean }>();
const activeView = defineModel<ViewId>("activeView", { required: true });
const sidebar = useSidebarStore();

/** Where a second press goes back to. */
const previousView = shallowRef<ViewId>("agent");

function toggle(view: ViewId) {
  if (activeView.value === view) {
    activeView.value = previousView.value;
    return;
  }
  if (!isOwnView(activeView.value)) previousView.value = activeView.value;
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
      :icon="GITHUB_VIEW.icon"
      :label="GITHUB_VIEW.label"
      :selected="activeView === 'github'"
      :aria-current="activeView === 'github' ? 'page' : undefined"
      @click="toggle('github')"
    />
    <IconButton
      :icon="TOOLBOX_VIEW.icon"
      :label="TOOLBOX_VIEW.label"
      :selected="activeView === 'toolbox'"
      :aria-current="activeView === 'toolbox' ? 'page' : undefined"
      @click="toggle('toolbox')"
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
    <CatPerch v-if="isOpen" place="left" />
  </nav>
</template>

<style scoped>
.footer {
  display: flex;
  align-items: center;
  gap: var(--space-1);
}
</style>
