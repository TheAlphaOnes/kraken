<script setup lang="ts">
import { computed, nextTick, shallowRef, useTemplateRef } from "vue";
import { Add, X, Edit, Magnifier } from "reicon-vue";
import IconButton from "./IconButton.vue";

export interface SessionItem {
  id: string;
  title: string;
  detail?: string;
  /** A data URL. */
  preview?: string | null;
  /** A heading over the items that have it. Those of one group follow each other. */
  group?: string;
}

const {
  items,
  activeId,
  title,
  createLabel,
  removeLabel,
  emptyText,
  shortcut,
  renames = false,
  canClearName = false,
} = defineProps<{
  items: SessionItem[];
  activeId: string | null;
  title: string;
  /** Without it, the user can add nothing here. */
  createLabel?: string;
  /** The verb for one item, such as "Close" or "Delete". */
  removeLabel?: string;
  /** Why there is nothing in the list. */
  emptyText?: string;
  shortcut?: string;
  renames?: boolean;
  /** An empty name gives an item the one that it had by itself. */
  canClearName?: boolean;
}>();

const emit = defineEmits<{
  select: [id: string];
  create: [];
  remove: [id: string];
  rename: [id: string, title: string];
}>();

const query = shallowRef("");
const editing = shallowRef<string | null>(null);
const draft = shallowRef("");
const root = useTemplateRef<HTMLElement>("root");

const shown = computed(() => {
  const wanted = query.value.trim().toLowerCase();
  return items.filter((item) => item.title.toLowerCase().includes(wanted));
});

async function startRename(item: SessionItem) {
  editing.value = item.id;
  draft.value = item.title;
  await nextTick();
  root.value?.querySelector<HTMLInputElement>(".rename")?.select();
}

function finishRename(save: boolean) {
  const id = editing.value;
  if (id === null) return; // Already done. Removing the field also blurs it.
  editing.value = null;
  const next = draft.value.trim();
  if (save && (next || canClearName)) emit("rename", id, next);
}
</script>

<template>
  <section ref="root" class="sessions" :aria-label="title">
    <!-- The top row of the sidebar, so it also moves the window. -->
    <header class="header" data-tauri-drag-region>
      <h2 class="title">{{ title }}</h2>
      <IconButton
        v-if="createLabel"
        small
        :icon="Add"
        :label="createLabel"
        :shortcut="shortcut"
        @click="emit('create')"
      />
    </header>
    <slot name="filter" />

    <label v-if="items.length > 1" class="search">
      <Magnifier :size="14" aria-hidden="true" />
      <input
        v-model="query"
        class="field"
        type="text"
        placeholder="Search"
        :aria-label="`Search ${title.toLowerCase()}`"
        autocomplete="off"
        spellcheck="false"
        @keydown.esc="query = ''"
      />
    </label>

    <ul v-if="shown.length > 0" class="list">
      <template v-for="(item, index) in shown" :key="item.id">
        <li v-if="item.group && item.group !== shown[index - 1]?.group" class="group" role="presentation">
          <h3>{{ item.group }}</h3>
        </li>
        <li class="item" :class="{ active: item.id === activeId }">
          <input
            v-if="editing === item.id"
            v-model="draft"
            class="rename"
            type="text"
            :aria-label="`New name for ${item.title}`"
            :placeholder="canClearName ? 'Its own title' : undefined"
            spellcheck="false"
            @keydown.enter="finishRename(true)"
            @keydown.esc.stop="finishRename(false)"
            @blur="finishRename(true)"
          />
          <template v-else>
            <button
              type="button"
              class="open"
              :aria-current="item.id === activeId ? 'true' : undefined"
              @click="emit('select', item.id)"
              @dblclick="renames && startRename(item)"
            >
              <span v-if="item.preview !== undefined" class="preview">
                <img v-if="item.preview" :src="item.preview" alt="" draggable="false" />
              </span>
              <slot name="icon" :item="item" />
              <span class="name">{{ item.title }}</span>
              <slot name="detail" :item="item"
                ><span v-if="item.detail" class="detail">{{ item.detail }}</span></slot
              >
            </button>
            <span class="actions">
              <IconButton
                small
                v-if="renames"
                :icon="Edit"
                :label="`Rename ${item.title}`"
                @click="startRename(item)"
              />
              <slot name="actions" :item="item" />
              <IconButton
                v-if="removeLabel"
                small
                :icon="X"
                :label="`${removeLabel} ${item.title}`"
                @click="emit('remove', item.id)"
              />
            </span>
          </template>
        </li>
      </template>
    </ul>
    <p v-else class="empty">
      {{ items.length === 0 ? (emptyText ?? `${title} you open are listed here.`) : "Nothing matches your search." }}
    </p>
  </section>
</template>

<style scoped>
.sessions {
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
  justify-content: space-between;
  height: var(--header-height);
  /* Lines up with the titles and the buttons of the rows. */
  padding: 0 0 0 var(--space-2);
}

.title {
  margin: 0;
  font-size: var(--text-small);
  font-weight: 600;
  pointer-events: none;
}

/* Buttons the size of a row, which is the smallest they can be hit at. */
.sessions {
  --control-size: 28px;
  --hit-target: 28px;
}

.search,
.item {
  display: flex;
  flex: none;
  align-items: center;
  height: var(--control-size);
  border-radius: var(--radius-small);
  color: var(--text-secondary);
  font-size: var(--text-small);
}

.search {
  gap: var(--space-2);
  padding-inline: var(--space-2);
}

.search:focus-within {
  background: var(--bg-hover);
}

.field,
.rename {
  flex: 1;
  min-width: 0;
  padding: 0;
  border: 0;
  outline: none;
  background: none;
  color: var(--text-primary);
  font: inherit;
}

.rename::placeholder {
  color: var(--text-tertiary);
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

.group h3 {
  margin: 0;
  padding: var(--space-2) var(--space-2) var(--space-1);
  color: var(--text-tertiary);
  font-size: 12px;
  font-weight: 600;
}

.item {
  min-width: 0;
  transition:
    color var(--duration-fast) var(--ease-out),
    background-color var(--duration-fast) var(--ease-out);
}

.item:hover {
  background: var(--bg-hover);
}

.item.active {
  background: var(--bg-selected);
  color: var(--text-primary);
}

.rename {
  height: 100%;
  padding-inline: var(--space-2);
  border-radius: var(--radius-small);
  box-shadow: inset 0 0 0 1px var(--border-strong);
}

.open {
  display: flex;
  flex: 1;
  align-items: center;
  gap: var(--space-2);
  min-width: 0;
  height: 100%;
  padding: 0 var(--space-2);
  border: 0;
  border-radius: var(--radius-small);
  background: none;
  font: inherit;
  text-align: left;
}

.preview {
  flex: none;
  width: 26px;
  height: 18px;
  border-radius: 3px;
  background: var(--bg-panel);
  overflow: hidden;
}

.preview img {
  display: block;
  width: 100%;
  height: 100%;
  object-fit: contain;
}

.name {
  flex: 1;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.detail {
  flex: none;
  max-width: 45%;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
  color: var(--accent-text);
  font-size: 12px;
}

/* Takes no room until it is needed, so titles can use the full width. */
.actions {
  position: absolute;
  display: flex;
  opacity: 0;
  pointer-events: none;
}

.item:hover .actions,
.item:focus-within .actions {
  position: static;
  opacity: 1;
  pointer-events: auto;
}

.empty {
  margin: 0;
  padding: var(--space-1) var(--space-2);
  color: var(--text-secondary);
  font-size: var(--text-small);
}
</style>
