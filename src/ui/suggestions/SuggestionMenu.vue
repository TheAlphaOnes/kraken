<script setup lang="ts">
import { computed, nextTick, useTemplateRef, watch } from "vue";
import type { SuggestionItem } from "./use-suggestion-menu";

const { id, items, activeIndex, query, label, emptyText } = defineProps<{
  id: string;
  items: SuggestionItem[];
  activeIndex: number;
  /** The typed text, marked in the names. */
  query: string;
  label: string;
  emptyText: string;
}>();

const emit = defineEmits<{ choose: [item: SuggestionItem]; point: [index: number] }>();

const list = useTemplateRef<HTMLElement>("list");

const rows = computed(() =>
  items.map((item, index) => ({
    item,
    index,
    startsGroup: item.group !== items[index - 1]?.group,
    name: marked(item.label),
  })),
);

function marked(name: string): { before: string; match: string; after: string } {
  const start = query ? name.toLowerCase().indexOf(query.toLowerCase()) : -1;
  if (start < 0) return { before: name, match: "", after: "" };
  const end = start + query.length;
  return { before: name.slice(0, start), match: name.slice(start, end), after: name.slice(end) };
}

watch(
  () => activeIndex,
  async () => {
    await nextTick();
    list.value?.querySelector("[aria-selected=true]")?.scrollIntoView({ block: "nearest" });
  },
);
</script>

<template>
  <!-- Pressing the mouse here must not take the focus out of the editor. -->
  <div
    :id="id"
    ref="list"
    class="menu"
    role="listbox"
    :aria-label="label"
    @mousedown.prevent
  >
    <template v-for="{ item, index, startsGroup, name } in rows" :key="item.id">
      <p v-if="startsGroup" class="group" role="presentation">{{ item.group }}</p>
      <div
        :id="`${id}-${index}`"
        class="option"
        :class="{ active: index === activeIndex }"
        role="option"
        :aria-selected="index === activeIndex"
        @mousemove="index !== activeIndex && emit('point', index)"
        @click="emit('choose', item)"
      >
        <component :is="item.icon" class="icon" :size="15" aria-hidden="true" />
        <span class="label">{{ name.before }}<span class="match">{{ name.match }}</span>{{ name.after }}</span>
        <span class="description">{{ item.description }}</span>
      </div>
    </template>
    <p v-if="items.length === 0" class="empty">
      {{ emptyText }}
    </p>
  </div>
</template>

<style scoped>
/* Without a frame. The place that shows it gives it a surface. */
.menu {
  max-height: 340px;
  padding: var(--space-2);
  font-size: var(--text-small);
  overflow-y: auto;
  overscroll-behavior: contain;
}

.group {
  margin: 0;
  padding: var(--space-2) var(--space-2) var(--space-1);
  color: var(--text-tertiary);
  font-size: 12px;
}

.group:first-child {
  padding-top: var(--space-1);
}

.empty {
  margin: 0;
  padding: var(--space-1) var(--space-2);
  color: var(--text-secondary);
}

.option {
  display: flex;
  align-items: center;
  gap: var(--space-2);
  height: 32px;
  padding-inline: var(--space-2);
  border-radius: var(--radius-medium);
  cursor: default;
}

.option.active {
  background: var(--bg-hover);
}

.icon {
  flex: none;
  color: var(--text-tertiary);
}

.active > .icon {
  color: var(--text-primary);
}

.label {
  flex: none;
  max-width: 60%;
  overflow: hidden;
  font-weight: 500;
  text-overflow: ellipsis;
  white-space: pre;
}

.match {
  color: var(--accent-text);
}

.description {
  flex: 1;
  overflow: hidden;
  color: var(--text-tertiary);
  text-overflow: ellipsis;
  white-space: nowrap;
}
</style>
