<script setup lang="ts">
import { shallowRef } from "vue";
import { Archive } from "reicon-vue";
import { shortcutLabel } from "../../lib/platform";
import IconButton from "../../ui/IconButton.vue";
import { useInboxStore } from "../../features/inbox/inbox-store";
import { useSidebarStore } from "../sidebar-store";
import { INBOX_VIEW, SETTINGS_VIEW, TOOLBOX_VIEW, USAGE_VIEW, isOwnView, type ViewId } from "../views";

const activeView = defineModel<ViewId>("activeView", { required: true });
const sidebar = useSidebarStore();
const inbox = useInboxStore();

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
    <span class="inbox" :class="{ marked: inbox.hasNews && activeView !== 'inbox' }">
      <IconButton
        :icon="INBOX_VIEW.icon"
        :label="INBOX_VIEW.label"
        :selected="activeView === 'inbox'"
        :aria-current="activeView === 'inbox' ? 'page' : undefined"
        @click="toggle('inbox')"
      />
    </span>
    <IconButton
      :icon="SETTINGS_VIEW.icon"
      :label="SETTINGS_VIEW.label"
      :shortcut="shortcutLabel(',')"
      :selected="activeView === 'settings'"
      :aria-current="activeView === 'settings' ? 'page' : undefined"
      @click="toggle('settings')"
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
  </nav>
</template>

<style scoped>
.footer {
  display: flex;
  align-items: center;
  gap: var(--space-1);
}

.inbox {
  position: relative;
  display: flex;
}

.marked::after {
  position: absolute;
  top: 6px;
  right: 6px;
  width: 6px;
  height: 6px;
  border-radius: 50%;
  background: var(--accent-text);
  content: "";
  pointer-events: none;
}
</style>
