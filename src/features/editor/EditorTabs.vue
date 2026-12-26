<script setup lang="ts">
import { storeToRefs } from "pinia";
import { nextTick, onMounted, useTemplateRef, watch } from "vue";
import { BookOpen, Code, X } from "reicon-vue";
import { shortcutLabel } from "../../lib/platform";
import { useSettingsStore } from "../../lib/settings";
import FileIcon from "../../ui/file-icons/FileIcon.vue";
import IconButton from "../../ui/IconButton.vue";
import CatPerch from "../pet/CatPerch.vue";
import { useOpenFilesStore } from "./open-files-store";

/** The open file can also show as a page. */
const { hasPage } = defineProps<{ hasPage: boolean }>();

const settings = useSettingsStore();
const MODES = [
  { icon: Code, label: "Text", isPage: false },
  { icon: BookOpen, label: "Page", isPage: true },
] as const;

const openFiles = useOpenFilesStore();
const { tabs, activePath } = storeToRefs(openFiles);
const { activate, requestClose } = openFiles;
const bar = useTemplateRef<HTMLElement>("bar");

async function showActive() {
  await nextTick();
  bar.value?.querySelector(".active")?.scrollIntoView({ block: "nearest", inline: "nearest" });
}

onMounted(showActive);
watch(activePath, showActive);
</script>

<template>
  <div class="bar">
    <nav ref="bar" class="tabs" aria-label="Open files">
      <div
        v-for="tab in tabs"
        :key="tab.path"
        class="tab"
        :class="{ active: tab.path === activePath, unsaved: tab.isUnsaved }"
        :title="tab.path"
        @mousedown.middle.prevent
        @auxclick.middle="requestClose(tab.path)"
      >
        <button
          type="button"
          class="open"
          :aria-current="tab.path === activePath ? 'true' : undefined"
          @click="activate(tab.path)"
        >
          <FileIcon :name="tab.title" />
          <span class="name">{{ tab.title }}</span>
          <span v-if="tab.folder" class="folder">{{ tab.folder }}</span>
          <span v-if="tab.isUnsaved" class="dot" role="img" aria-label="Not saved" />
        </button>
        <IconButton class="close" small :icon="X" :label="`Close ${tab.title}`" @click="requestClose(tab.path)" />
      </div>
    </nav>
    <CatPerch place="tabs" :drop="5" />
    <div v-if="hasPage" class="modes" role="group" aria-label="Show the file as">
      <button
        v-for="{ icon, label, isPage } in MODES"
        :key="label"
        type="button"
        class="mode"
        :aria-label="label"
        :title="`${label} (${shortcutLabel('V', { shift: true })})`"
        :aria-pressed="settings.editorRendersMarkdown === isPage"
        @click="settings.editorRendersMarkdown = isPage"
      >
        <component :is="icon" :size="15" aria-hidden="true" />
      </button>
    </div>
  </div>
</template>

<style scoped>
/* Sits on the bottom bar, and has its look and its width. */
.bar {
  display: flex;
  gap: 3px;
  max-width: var(--composer-width);
  height: var(--editor-tabs-height);
  padding: 3px;
  border-radius: var(--radius-large);
  background: var(--bg-root);
  box-shadow: var(--shadow-panel);
}

.tabs {
  display: flex;
  flex: 0 1 auto;
  gap: 2px;
  min-width: 0;
  overflow-x: auto;
  scrollbar-width: none;
}

.modes {
  display: flex;
  flex: none;
  margin-left: auto;
  gap: 2px;
}

.mode {
  display: grid;
  place-items: center;
  width: 30px;
  padding: 0;
  border: 0;
  border-radius: var(--radius-medium);
  background: none;
  color: var(--text-tertiary);
  transition: color var(--duration-fast) var(--ease-out);
}

.mode:is(:hover, :focus-visible) {
  outline: none;
  color: var(--text-primary);
}

.mode[aria-pressed="true"] {
  background: var(--bg-selected);
  color: var(--text-primary);
}

.tab {
  position: relative;
  display: flex;
  flex: none;
  align-items: center;
  max-width: 220px;
  border-radius: var(--radius-medium);
  color: var(--text-secondary);
  font-size: var(--text-small);
  transition:
    color var(--duration-fast) var(--ease-out),
    background-color var(--duration-fast) var(--ease-out);
}

.tab:hover {
  background: var(--bg-hover);
}

.tab.active {
  background: var(--bg-selected);
  color: var(--text-primary);
}

.open {
  display: flex;
  align-items: center;
  gap: 6px;
  min-width: 0;
  height: 100%;
  padding: 0 28px 0 var(--space-2);
  border: 0;
  border-radius: inherit;
  background: none;
  font: inherit;
}

.name,
.folder {
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.folder {
  color: var(--text-tertiary);
  font-size: 12px;
}

/* The close button and the dot share one place, so the name never moves. */
.dot,
.close {
  position: absolute;
  top: 50%;
  right: 2px;
  margin-top: -12px;
}

.dot {
  right: 11px;
  width: 6px;
  height: 6px;
  margin-top: -3px;
  border-radius: 50%;
  background: var(--accent);
}

.close {
  opacity: 0;
}

.tab:is(:hover, :focus-within) > .close,
.tab.active:not(.unsaved) > .close {
  opacity: 1;
}

.tab:is(:hover, :focus-within) .dot {
  opacity: 0;
}
</style>
