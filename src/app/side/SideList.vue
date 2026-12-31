<script setup lang="ts">
import { computed, inject, onBeforeUnmount, onMounted, shallowRef, useId, useTemplateRef, watch } from "vue";
import { Check, Magnifier, X, type IconComponent } from "reicon-vue";
import { webApi } from "../../features/web/api";
import { hasMainModifier, shortcutLabel } from "../../lib/platform";
import { useCover } from "../../ui/covers";
import { PANEL_HOST } from "../../ui/panel-host";
import { MARK_LABELS, type Mark } from "./side-apps";

export interface SideEntry {
  id: string;
  title: string;
  detail?: string;
  /** Also found by the search, such as the kind of the app. */
  keywords?: string;
  icon: IconComponent;
  mark?: Mark;
  isCurrent?: boolean;
  /** Missing for what cannot be closed. */
  close?: () => void;
  /** Missing for one that only leads to `entries`. */
  run?: () => void;
  /** A further step. The search looks in them at once. */
  entries?: SideEntry[];
}

/** The apps of the right sidebar: the open ones, then what can be opened. */
const { open, more } = defineProps<{ open: SideEntry[]; more: SideEntry[] }>();
/** `cancelled`: closed by the keyboard, so the focus has to go back. */
const emit = defineEmits<{ leave: [cancelled: boolean] }>();

const id = useId();
const root = useTemplateRef<HTMLElement>("root");
const field = useTemplateRef<HTMLInputElement>("field");
const list = useTemplateRef<HTMLElement>("list");
const query = shallowRef("");
const activeIndex = shallowRef(0);
/** The further step that is open, by the id of its entry. */
const step = shallowRef<string | null>(null);

/** Lower is better: the whole text, its start, the start of a word, or anywhere. Null without a match. */
function rank(wanted: string, texts: (string | undefined)[]): number | null {
  let best: number | null = null;
  for (const text of texts) {
    const value = text?.toLowerCase();
    if (!value?.includes(wanted)) continue;
    const at = value === wanted ? 0 : value.startsWith(wanted) ? 1 : 2;
    const score = at < 2 ? at : ` ${value.replace(/[-_./\\]/g, " ")}`.includes(` ${wanted}`) ? 2 : 3;
    if (best === null || score < best) best = score;
  }
  return best;
}

function search(entries: SideEntry[]): SideEntry[] {
  const wanted = query.value.trim().toLowerCase();
  if (!wanted) return entries;
  return entries
    .flatMap((entry) => {
      const score = rank(wanted, [entry.title, entry.detail, entry.keywords]);
      return score === null ? [] : [{ entry, score }];
    })
    .sort((a, b) => a.score - b.score)
    .map(({ entry }) => entry);
}

const further = computed(() => more.find((entry) => entry.id === step.value)?.entries);
/** The open ones first, also in a search. */
const shown = computed(() => {
  if (further.value) return search(further.value);
  const isSearching = query.value.trim() !== "";
  const rest = isSearching ? more.flatMap((entry) => [entry, ...(entry.entries ?? [])]) : more;
  return [...search(open), ...search(rest)];
});
const firstNew = computed(() => shown.value.findIndex((entry) => !open.includes(entry)));

watch(query, () => (activeIndex.value = 0));
watch(shown, ({ length }) => (activeIndex.value = Math.max(0, Math.min(activeIndex.value, length - 1))));
watch(activeIndex, () => list.value?.querySelector("[aria-selected=true]")?.scrollIntoView({ block: "nearest" }), {
  flush: "post",
});

function choose(entry: SideEntry) {
  if (entry.entries) {
    step.value = entry.id;
    query.value = "";
    activeIndex.value = 0;
    field.value?.focus();
    return;
  }
  emit("leave", false);
  entry.run?.();
}

function handleKey(event: KeyboardEvent) {
  if (event.isComposing) return;
  const count = shown.value.length;
  const by = event.key === "ArrowDown" ? 1 : event.key === "ArrowUp" ? -1 : 0;
  const entry = shown.value[activeIndex.value];
  if (by !== 0 && count > 0) activeIndex.value = (activeIndex.value + by + count) % count;
  else if (event.key === "Enter" && entry) choose(entry);
  else if (event.key === "Backspace" && hasMainModifier(event) && entry?.close) entry.close();
  else if (event.key === "Escape") {
    if (step.value) step.value = null;
    else if (query.value) query.value = "";
    else emit("leave", true);
  } else if (event.key !== "Tab") return;
  else return emit("leave", true);
  event.preventDefault();
  event.stopPropagation();
}

// A page of the web lies above the window and gives way. A sidebar that only floats waits for the list.
useCover(root);
const release = inject(PANEL_HOST, null)?.hold();

function closeOutside({ target }: Event) {
  // Its button closes it by itself.
  if (!root.value?.contains(target as Node) && !(target as Element).closest("[data-apps-button]")) emit("leave", false);
}

onMounted(() => {
  window.addEventListener("pointerdown", closeOutside, { capture: true });
  // The keys can be with a page of the web, which is not part of the app.
  void webApi.focus(null).catch((reason) => console.error("The keys stayed with the web page.", reason));
  field.value?.focus();
});
onBeforeUnmount(() => {
  window.removeEventListener("pointerdown", closeOutside, { capture: true });
  release?.();
});
</script>

<template>
  <div ref="root" class="menu list-of-apps" @keydown="handleKey">
    <label class="search">
      <Magnifier :size="14" aria-hidden="true" />
      <input
        ref="field"
        v-model="query"
        class="field"
        type="text"
        role="combobox"
        :placeholder="further ? 'Search projects' : 'Search apps'"
        :aria-label="further ? 'Search projects' : 'Search apps'"
        aria-expanded="true"
        :aria-controls="id"
        :aria-activedescendant="shown.length > 0 ? `${id}-${activeIndex}` : undefined"
        autocomplete="off"
        spellcheck="false"
      />
    </label>
    <div :id="id" ref="list" class="list" role="listbox" aria-label="Apps" @mousedown.prevent>
      <div
        v-for="(entry, i) in shown"
        :id="`${id}-${i}`"
        :key="entry.id"
        class="option entry"
        :class="{ active: i === activeIndex, apart: i === firstNew && i > 0 }"
        role="option"
        :aria-selected="i === activeIndex"
        :title="entry.detail ? `${entry.title} · ${entry.detail}` : entry.title"
        @mousemove="activeIndex = i"
        @click="choose(entry)"
      >
        <component :is="entry.icon" class="icon" :size="14" aria-hidden="true" />
        <span class="words">
          <span class="name">{{ entry.title }}</span>
          <span v-if="entry.detail" class="detail">{{ entry.detail }}</span>
        </span>
        <span
          v-if="entry.mark"
          class="mark"
          :class="entry.mark"
          role="img"
          :aria-label="MARK_LABELS[entry.mark]"
          :title="MARK_LABELS[entry.mark]"
          :data-progress="entry.mark === 'working' || undefined"
        />
        <Check v-if="entry.isCurrent" class="current" :size="14" aria-label="In front" />
        <button
          v-if="entry.close && i === activeIndex"
          type="button"
          class="close"
          tabindex="-1"
          :aria-label="`Close ${entry.title}`"
          :title="`Close (${shortcutLabel('⌫')})`"
          @click.stop="entry.close()"
        >
          <X :size="14" aria-hidden="true" />
        </button>
      </div>
      <p v-if="shown.length === 0" class="note">Nothing has this name.</p>
    </div>
  </div>
</template>

<style scoped src="../../ui/picker-menu.css"></style>
<style scoped src="./marks.css"></style>
<style scoped>
.list-of-apps {
  display: flex;
  flex-direction: column;
  right: var(--space-2);
  bottom: calc(var(--control-size) + var(--space-1));
  left: var(--space-2);
  max-height: calc(100% - var(--control-size) - var(--header-height));
}

.search {
  display: flex;
  flex: none;
  align-items: center;
  gap: var(--space-2);
  height: var(--control-size);
  padding-inline: var(--space-2);
  color: var(--text-tertiary);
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
  color: var(--text-tertiary);
}

.list {
  min-height: 0;
  overflow-y: auto;
  overscroll-behavior: contain;
}

.entry {
  height: auto;
  min-height: var(--control-size);
}

.apart {
  margin-top: var(--space-2);
}

.words {
  display: grid;
  flex: 1;
  min-width: 0;
}

.detail {
  overflow: hidden;
  color: var(--text-tertiary);
  font-size: 12px;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.current {
  flex: none;
  color: var(--accent-text);
}

.close {
  display: grid;
  flex: none;
  place-items: center;
  width: 20px;
  height: 20px;
  padding: 0;
  border: 0;
  background: none;
  color: var(--text-tertiary);
}

.close:hover {
  color: var(--text-primary);
}
</style>
