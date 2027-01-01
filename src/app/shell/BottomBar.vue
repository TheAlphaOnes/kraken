<script setup lang="ts">
import { storeToRefs } from "pinia";
import { computed } from "vue";
import { SidebarLeft, SidebarRight } from "reicon-vue";
import { useSettingsPageStore } from "../../features/settings/settings-page-store";
import IconButton from "../../ui/IconButton.vue";
import { baseName, useProjectStore } from "../../features/project/project-store";
import { isDirty, useOpenFilesStore } from "../../features/editor/open-files-store";
import UpdateNotice from "../../features/updates/UpdateNotice.vue";
import CatPerch from "../../features/pet/CatPerch.vue";
import { viewLabel, type ViewId } from "../views";
import SessionNews from "./SessionNews.vue";
import ViewSwitcher from "./ViewSwitcher.vue";

const { leftOpen, rightOpen, shortcuts, chat } = defineProps<{
  leftOpen: boolean;
  rightOpen: boolean;
  shortcuts: { left: string; right: string };
  /** The open chat. */
  chat?: string;
}>();

const emit = defineEmits<{
  toggleLeft: [];
  toggleRight: [];
  openChat: [id: string];
}>();

const activeView = defineModel<ViewId>("activeView", { required: true });

const projects = useProjectStore();
const { project } = storeToRefs(projects);
const { choose } = projects;
const { active: openFile } = storeToRefs(useOpenFilesStore());

const place = computed(() => {
  const file = activeView.value === "editor" ? openFile.value : undefined;
  if (!file) return { label: viewLabel(activeView.value) };
  return { label: baseName(file.path), title: file.path, isUnsaved: isDirty(file) };
});

function showUpdates() {
  useSettingsPageStore().page = "general";
  activeView.value = "settings";
}
</script>

<template>
  <footer class="bottom-bar">
    <IconButton
      :icon="SidebarLeft"
      :label="leftOpen ? 'Hide left sidebar' : 'Show left sidebar'"
      :shortcut="shortcuts.left"
      :aria-expanded="leftOpen"
      @click="emit('toggleLeft')"
    />
    <SessionNews
      v-if="!leftOpen"
      :in-center="activeView === 'agent' ? chat : undefined"
      @open="emit('openChat', $event)"
    />
    <div class="location">
      <button
        type="button"
        class="project"
        :title="project ? `${project.path} (press to open another)` : undefined"
        @click="choose"
      >
        {{ project?.name ?? "Open a folder" }}
      </button>
      <span class="separator" aria-hidden="true">/</span>
      <span class="view" :title="place.title">{{ place.label }}</span>
      <span v-if="place.isUnsaved" class="unsaved">Not saved</span>
    </div>
    <UpdateNotice @open="showUpdates" />
    <CatPerch place="bar" :drop="6" />
    <ViewSwitcher v-model="activeView" />
    <span class="divider" aria-hidden="true" />
    <IconButton
      :icon="SidebarRight"
      :label="rightOpen ? 'Hide right sidebar' : 'Show right sidebar'"
      :shortcut="shortcuts.right"
      :aria-expanded="rightOpen"
      @click="emit('toggleRight')"
    />
  </footer>
</template>

<style scoped>
.bottom-bar {
  display: flex;
  align-items: center;
  gap: var(--space-2);
  width: 100%;
  max-width: var(--composer-width);
  height: var(--bottom-bar-height);
  padding: var(--space-1);
  border-radius: var(--radius-large);
  background: var(--bg-root);
  box-shadow: var(--shadow-panel);
}

/* Keeps the views at the right end, also without the room for the cat. */
.location {
  display: flex;
  gap: var(--space-2);
  min-width: 0;
  margin: 0 auto 0 0;
  overflow: hidden;
  font-size: var(--text-small);
  white-space: nowrap;
}

.project {
  padding: 0;
  border: 0;
  background: none;
  color: var(--text-secondary);
}

.project:hover {
  color: var(--text-primary);
}

.project,
.view {
  overflow: hidden;
  text-overflow: ellipsis;
}

.unsaved {
  color: var(--text-tertiary);
}

.separator {
  color: var(--border-strong);
}

.view {
  font-weight: 500;
}

.divider {
  width: 1px;
  height: var(--space-4);
  background: var(--border-default);
}

/* Below this width the highlighted view already says where you are. */
@container center (max-width: 456px) {
  .project,
  .separator,
  .view {
    display: none;
  }
}
</style>
