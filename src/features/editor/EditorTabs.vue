<script setup lang="ts">
import { storeToRefs } from "pinia";
import { nextTick, onMounted, useTemplateRef, watch } from "vue";
import { X } from "reicon-vue";
import FileIcon from "../../ui/file-icons/FileIcon.vue";
import IconButton from "../../ui/IconButton.vue";
import { useOpenFilesStore } from "./open-files-store";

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
</template>

<style scoped>
/* Sits on the bottom bar, and has its look and its width. */
.tabs {
  display: flex;
  gap: 2px;
  max-width: var(--composer-width);
  height: var(--editor-tabs-height);
  padding: 3px;
  border: 1px solid var(--border-default);
  border-radius: var(--radius-large);
  background: var(--bg-root);
  box-shadow: var(--shadow-panel);
  overflow-x: auto;
  scrollbar-width: none;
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
