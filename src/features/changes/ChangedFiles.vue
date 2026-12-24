<script setup lang="ts">
import { storeToRefs } from "pinia";
import { computed, shallowRef } from "vue";
import { Magnifier, MessageText } from "reicon-vue";
import FileIcon from "../../ui/file-icons/FileIcon.vue";
import { baseName, parentFolder } from "../project/project-store";
import { useChangesStore } from "./changes-store";
import LineCount from "./LineCount.vue";

/** The right sidebar of the changes. */
const changes = useChangesStore();
const { files, active, chosen, comments } = storeToRefs(changes);
const query = shallowRef("");
const shown = computed(() =>
  (files.value ?? []).filter(({ path }) => path.toLowerCase().includes(query.value.trim().toLowerCase())),
);
const isCommented = (path: string) => comments.value.some((comment) => comment.path === path);
</script>

<template>
  <section class="files" aria-label="Changed files">
    <header class="header" data-tauri-drag-region>
      <h2 class="title">Changed files</h2>
      <span v-if="files?.length" class="count">{{ files.length }}</span>
    </header>
    <label v-if="files && files.length > 1" class="search">
      <Magnifier :size="14" aria-hidden="true" />
      <input
        v-model="query"
        class="field"
        type="text"
        placeholder="Search"
        aria-label="Search changed files"
        autocomplete="off"
        spellcheck="false"
        @keydown.esc="query = ''"
      />
    </label>
    <ul v-if="shown.length > 0" class="list">
      <li v-for="file in shown" :key="file.path">
        <button
          type="button"
          class="file"
          :class="{ active: file === active, removed: file.kind === 'removed' }"
          :aria-current="file === active ? 'true' : undefined"
          :title="file.path"
          @click="chosen = file.path"
        >
          <FileIcon class="icon" :name="baseName(file.path)" />
          <span class="name">{{ baseName(file.path) }}</span>
          <span class="folder">{{ parentFolder(file.path) }}</span>
          <MessageText v-if="isCommented(file.path)" class="commented" :size="14" aria-label="Has a comment" />
          <LineCount :change="file" />
        </button>
      </li>
    </ul>
    <p v-else-if="files?.length" class="empty">Nothing matches your search.</p>
  </section>
</template>

<style scoped>
.files {
  display: flex;
  flex-direction: column;
  gap: var(--space-1);
  height: 100%;
  padding: 0 var(--space-2) var(--space-2);
}

.header {
  display: flex;
  flex: none;
  align-items: center;
  gap: var(--space-2);
  height: var(--header-height);
  padding-left: var(--space-2);
  font-size: var(--text-small);
}

.header > * {
  pointer-events: none;
}

.title {
  margin: 0;
  font-size: inherit;
  font-weight: 600;
}

.count {
  color: var(--text-tertiary);
}

.search,
.file {
  display: flex;
  flex: none;
  align-items: center;
  gap: var(--space-2);
  width: 100%;
  height: 28px;
  padding-inline: var(--space-2);
  border: 0;
  border-radius: var(--radius-small);
  background: none;
  color: var(--text-secondary);
  font: inherit;
  font-size: var(--text-small);
  text-align: left;
}

.search:focus-within {
  background: var(--bg-hover);
}

.field {
  flex: 1;
  min-width: 0;
  padding: 0;
  border: 0;
  outline: none;
  background: none;
  color: var(--text-primary);
  font: inherit;
}

.field::placeholder {
  color: var(--text-secondary);
}

.list {
  display: grid;
  flex: 1;
  align-content: start;
  gap: 1px;
  min-height: 0;
  margin: 0;
  padding: 0;
  overflow-y: auto;
  list-style: none;
}

.file {
  transition:
    color var(--duration-fast) var(--ease-out),
    background-color var(--duration-fast) var(--ease-out);
}

.file:hover {
  background: var(--bg-hover);
}

.file.active {
  background: var(--bg-selected);
  color: var(--text-primary);
}

.icon,
.commented {
  flex: none;
}

.commented {
  color: var(--accent);
}

.name,
.folder {
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.removed .name {
  text-decoration: line-through;
}

.folder {
  flex: 1 9999;
  min-width: 0;
  color: var(--text-tertiary);
  font-size: 12px;
}

.empty {
  margin: 0;
  padding: var(--space-1) var(--space-2);
  color: var(--text-secondary);
  font-size: var(--text-small);
}
</style>
