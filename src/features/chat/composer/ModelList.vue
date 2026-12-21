<script setup lang="ts">
import { computed, shallowRef, useId, useTemplateRef, watch } from "vue";
import { Check, Star } from "reicon-vue";
import { AGENTS } from "../agents";
import type { Agent, Model } from "../agents/agent";
import { useAgentsStore, type Setup } from "../agents/agents-store";
import ExternalLink from "../markdown/ExternalLink.vue";

const { agent, setup } = defineProps<{ agent: Agent; setup: Setup }>();
const emit = defineEmits<{
  choose: [agent: Agent, model: Model];
  stepAgent: [step: number];
}>();

interface Row {
  agent: Agent;
  model: Model;
  group: string;
}

const agents = useAgentsStore();
const id = useId();
const search = useTemplateRef<HTMLInputElement>("search");
const list = useTemplateRef<HTMLElement>("list");

const query = shallowRef("");
const activeIndex = shallowRef(0);

const listing = computed(() => agents.listingOf(agent));
const wanted = computed(() => query.value.trim().toLowerCase());

const rows = computed<Row[]>(() => (wanted.value ? foundRows(wanted.value) : agentRows()));

function rowsOf(owner: Agent, group: (model: Model) => string): Row[] {
  const known = agents.listingOf(owner);
  if (known.type !== "ready") return [];
  return known.models.map((model) => ({
    agent: owner,
    model,
    group: group(model),
  }));
}

/** The starred models first, then the others by provider. */
function agentRows(): Row[] {
  const all = rowsOf(agent, (model) => model.detail ?? "");
  const starred = all.filter(({ model }) => agents.isStarred(agent, model));
  return [
    ...starred.map((row) => ({ ...row, group: "Starred" })),
    ...all
      .filter((row) => !starred.includes(row))
      .map((row) => ({
        ...row,
        group: row.group || (starred.length > 0 ? "All models" : ""),
      })),
  ];
}

/** A search looks at every agent, the chosen one first. */
function foundRows(text: string): Row[] {
  return [agent, ...AGENTS.filter((other) => other !== agent)]
    .flatMap((owner) => rowsOf(owner, () => owner.name))
    .filter(({ model: { name, detail = "" } }) => `${detail} ${name}`.toLowerCase().includes(text));
}

function isChosen(row: Row): boolean {
  return row.agent.id === setup.agent && row.model.id === agents.modelFor(setup)?.id;
}

function handleKey(event: KeyboardEvent) {
  const count = rows.value.length;
  const step = event.key === "ArrowDown" ? 1 : event.key === "ArrowUp" ? -1 : 0;
  const agentStep = event.key === "ArrowRight" ? 1 : event.key === "ArrowLeft" ? -1 : 0;
  const row = rows.value[activeIndex.value];
  if (step !== 0 && count > 0) activeIndex.value = (activeIndex.value + step + count) % count;
  else if (agentStep !== 0 && !query.value) emit("stepAgent", agentStep);
  else if (event.key === "Enter" && row) emit("choose", row.agent, row.model);
  else return;
  event.preventDefault();
}

// Starts at the model in use, also when the models arrive later.
watch(
  [() => agent, () => listing.value.type, wanted],
  () => {
    activeIndex.value = wanted.value ? 0 : Math.max(0, rows.value.findIndex(isChosen));
  },
  { immediate: true },
);
watch(
  [activeIndex, rows],
  () => list.value?.querySelector("[aria-selected=true]")?.scrollIntoView({ block: "nearest" }),
  { flush: "post" },
);

defineExpose({ focus: () => search.value?.focus() });
</script>

<template>
  <div class="pane">
    <input
      ref="search"
      v-model="query"
      class="search"
      type="text"
      role="combobox"
      placeholder="Search all models"
      aria-label="Search all models"
      aria-expanded="true"
      :aria-controls="id"
      :aria-activedescendant="rows.length > 0 ? `${id}-${activeIndex}` : undefined"
      autocomplete="off"
      spellcheck="false"
      @keydown="handleKey"
    />
    <!-- Pressing the mouse here must not take the focus out of the search. -->
    <div :id="id" ref="list" class="list" role="listbox" aria-label="Models" @mousedown.prevent>
      <template v-for="(row, i) in rows" :key="`${row.agent.id} ${row.model.id}`">
        <p v-if="row.group && row.group !== rows[i - 1]?.group" class="group" role="presentation">
          {{ row.group }}
        </p>
        <div class="row" :class="{ active: i === activeIndex }" role="presentation" @mousemove="activeIndex = i">
          <div
            :id="`${id}-${i}`"
            class="option"
            role="option"
            :aria-selected="i === activeIndex"
            @click="emit('choose', row.agent, row.model)"
          >
            <span class="name" :title="row.model.id">{{ row.model.name }}</span>
            <span v-if="row.model.detail && row.model.detail !== row.group" class="detail">
              {{ row.model.detail }}
            </span>
            <Check v-if="isChosen(row)" class="check" :size="14" aria-label="In use" />
          </div>
          <button
            type="button"
            class="star"
            :class="{ starred: agents.isStarred(row.agent, row.model) }"
            :tabindex="i === activeIndex ? 0 : -1"
            :aria-label="`Star ${row.model.name}`"
            :aria-pressed="agents.isStarred(row.agent, row.model)"
            title="Starred models come first"
            @click="agents.toggleStar(row.agent, row.model)"
          >
            <Star
              :size="14"
              :weight="agents.isStarred(row.agent, row.model) ? 'Filled' : 'Outline'"
              aria-hidden="true"
            />
          </button>
        </div>
      </template>
      <template v-if="rows.length === 0">
        <p v-if="listing.type === 'loading'" class="note">Loading…</p>
        <p v-else-if="wanted" class="note">No model has this name.</p>
        <p v-else-if="listing.type === 'failed'" class="note" role="alert">
          {{ listing.message }}
        </p>
        <p v-else-if="listing.type === 'missing'" class="note">
          {{ agent.name }} is not installed.
          <ExternalLink :href="listing.installUrl">How to install it</ExternalLink>
        </p>
        <p v-else-if="listing.type === 'signedOut'" class="note">
          {{ agent.name }} is not signed in. Run <code class="command">{{ listing.command }}</code> in a terminal, then
          open this again.
        </p>
        <p v-else class="note">{{ agent.name }} has no models yet.</p>
      </template>
    </div>
  </div>
</template>

<style scoped>
.pane {
  display: flex;
  flex-direction: column;
  min-height: 0;
  font-size: var(--text-small);
}

.search {
  flex: none;
  height: 44px;
  padding-inline: var(--space-4);
  border: 0;
  outline: none;
  background: none;
  color: var(--text-primary);
  font: inherit;
}

.search::placeholder {
  color: var(--text-tertiary);
}

.list {
  flex: 1;
  min-height: 0;
  padding: 0 var(--space-2) var(--space-2);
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
  padding-top: 0;
}

.row {
  display: flex;
  align-items: center;
  height: 32px;
  border-radius: var(--radius-medium);
}

.row.active {
  background: var(--bg-hover);
}

.option {
  display: flex;
  flex: 1;
  align-items: center;
  gap: var(--space-2);
  min-width: 0;
  height: 100%;
  padding-left: var(--space-2);
}

.name,
.detail {
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.detail {
  flex-shrink: 2;
  color: var(--text-tertiary);
}

.check {
  flex: none;
  color: var(--accent);
}

.star {
  display: grid;
  flex: none;
  place-items: center;
  width: 32px;
  height: 100%;
  padding: 0;
  border: 0;
  border-radius: var(--radius-medium);
  background: none;
  color: var(--text-tertiary);
  opacity: 0;
}

.active > .star,
.star.starred,
.star:focus-visible {
  opacity: 1;
}

.star:hover {
  color: var(--text-primary);
}

.star.starred {
  color: var(--accent);
}

.command {
  color: var(--text-primary);
  font: 12px var(--font-mono);
  user-select: text;
}

.note {
  margin: 0;
  padding: var(--space-1) var(--space-2);
  color: var(--text-secondary);
}
</style>
