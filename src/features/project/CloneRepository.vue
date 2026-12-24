<script setup lang="ts">
import { computed, onMounted, shallowRef, useId, useTemplateRef, watch } from "vue";
import { CheckCircle, Github, Globe, Lock, Magnifier, TriangleWarning, X } from "reicon-vue";
import { shortAge } from "../../lib/age";
import BrailleLoader from "../chat/BrailleLoader.vue";
import { projectApi, type CloneSnapshot, type CloneStage, type Repository } from "./api";
import { useCloneStore } from "./clone-store";

/** The repositories of the user on GitHub, and the address of any other, to work with one here. */
const emit = defineEmits<{ close: [] }>();

const clones = useCloneStore();
const id = useId();
const field = useTemplateRef<HTMLInputElement>("field");
const list = useTemplateRef<HTMLElement>("list");
const query = shallowRef("");
const problem = shallowRef("");
/** Undefined until GitHub has answered, null without a login. */
const repositories = shallowRef<Repository[] | null>();
/** The repository whose folder is being chosen. */
const choosing = shallowRef<string | null>(null);
const activeIndex = shallowRef(0);
const now = Date.now();

const STAGE_LABELS: Record<CloneStage, string> = {
  connecting: "Connecting",
  counting: "Counting objects",
  receiving: "Receiving objects",
  resolving: "Resolving deltas",
  checkout: "Checking out files",
};

const active = computed(() => clones.active);

const textOf = (reason: unknown) => String(reason).replace(/^(Git|GitHub): ((error|fatal): )?/, "");

const shown = computed(() => {
  const wanted = query.value.trim();
  const found = (repositories.value ?? []).filter(({ name, description }) =>
    `${name} ${description}`.toLowerCase().includes(wanted.toLowerCase()),
  );
  const isAddress = /\S[/:]\S/.test(wanted) && !/\s/.test(wanted);
  const isListed = found.some(({ name }) => name.toLowerCase() === wanted.toLowerCase());
  return isAddress && !isListed ? [{ name: wanted, description: "", isPrivate: false, pushedAt: "" }, ...found] : found;
});
const isOther = (name: string) => !repositories.value?.some((own) => own.name === name);

/** `owner/name`, as the user knows it. */
function labelOf(clone: CloneSnapshot): string {
  const found = clone.address.match(/[:/]([^/:]+\/[^/]+?)(?:\.git)?$/);
  return found?.[1] ?? clone.name;
}

function summaryOf(clone: CloneSnapshot): string {
  const parts = [STAGE_LABELS[clone.stage]];
  if (clone.percent !== null) parts.push(`${clone.percent}%`);
  if (clone.stalled) parts.push("Waiting for the server…");
  else if (clone.detail) parts.push(clone.detail);
  return parts.join(" · ");
}

function phaseOf(clone: CloneSnapshot): string {
  if (clone.phase === "running") return "Cloning";
  if (clone.phase === "done") return "Cloned";
  if (clone.phase === "cancelled") return "Cancelled";
  return "Could not clone";
}

const shortName = (name: string) => name.split("/").pop() ?? name;
const isCloning = (name: string) => clones.running.some((clone) => clone.name === shortName(name));

watch(query, () => (activeIndex.value = 0));
watch(activeIndex, () => list.value?.querySelector("[aria-selected=true]")?.scrollIntoView({ block: "nearest" }), {
  flush: "post",
});

async function load() {
  try {
    repositories.value = await projectApi.repositories();
  } catch (reason) {
    repositories.value = [];
    problem.value = `Could not list your repositories. ${textOf(reason)}`;
  }
}

async function start(name: string) {
  if (choosing.value || isCloning(name)) return;
  choosing.value = name;
  problem.value = "";
  try {
    // The system asks for the folder first.
    await clones.start(name);
  } catch (reason) {
    problem.value = textOf(reason);
  } finally {
    choosing.value = null;
    field.value?.focus();
  }
}

function act(action: Promise<unknown>) {
  action.catch((reason) => (problem.value = textOf(reason)));
}

function handleKey(event: KeyboardEvent) {
  if (event.isComposing) return;
  const count = shown.value.length;
  const step = event.key === "ArrowDown" ? 1 : event.key === "ArrowUp" ? -1 : 0;
  const activeRow = shown.value[activeIndex.value];
  if (step !== 0 && count > 0) activeIndex.value = (activeIndex.value + step + count) % count;
  else if (event.key === "Enter" && activeRow) void start(activeRow.name);
  else if (event.key === "Escape" && query.value) query.value = "";
  else if (event.key === "Escape") emit("close");
  else return;
  event.preventDefault();
}

void load();
onMounted(() => field.value?.focus({ preventScroll: true }));
</script>

<template>
  <section class="page" aria-label="Clone a repository">
    <label class="search">
      <Magnifier :size="16" aria-hidden="true" />
      <input
        ref="field"
        v-model="query"
        class="field"
        type="text"
        role="combobox"
        placeholder="Search your repositories or paste an address"
        aria-label="Search your repositories or paste an address"
        aria-expanded="true"
        :aria-controls="id"
        :aria-activedescendant="shown.length > 0 ? `${id}-${activeIndex}` : undefined"
        autocomplete="off"
        spellcheck="false"
        @keydown="handleKey"
      />
    </label>

    <p v-if="problem" class="note problem" role="alert">{{ problem }}</p>

    <!-- The clone that is running, or the one that failed, stays in front of the list. -->
    <section v-if="active" class="clone" :class="active.phase" aria-live="polite">
      <div class="clone-head">
        <BrailleLoader v-if="active.phase === 'running'" rhythm="work" />
        <TriangleWarning v-else-if="active.phase === 'failed'" class="failed" :size="14" aria-hidden="true" />
        <CheckCircle v-else-if="active.phase === 'done'" class="done" :size="14" aria-hidden="true" />
        <X v-else class="cancelled" :size="14" aria-hidden="true" />
        <span class="clone-name">{{ labelOf(active) }}</span>
        <span class="clone-phase">{{ phaseOf(active) }}</span>
        <button v-if="active.phase === 'running'" type="button" class="action" @click="act(clones.cancel(active.id))">
          Cancel
        </button>
        <template v-else>
          <button v-if="active.phase !== 'done'" type="button" class="action" @click="act(clones.retry(active.id))">
            Retry
          </button>
          <button v-if="active.phase === 'done'" type="button" class="action" @click="act(clones.open(active.id))">
            Open
          </button>
          <button type="button" class="action quiet" @click="act(clones.discard(active.id))">Dismiss</button>
        </template>
      </div>
      <p v-if="active.phase === 'running'" class="clone-detail">{{ summaryOf(active) }}</p>
      <p v-else-if="active.phase === 'failed'" class="clone-detail problem">{{ active.error ?? "Git failed." }}</p>
      <p v-else-if="active.phase === 'cancelled'" class="clone-detail">The clone was cancelled.</p>
      <p class="clone-place" :title="active.destination">{{ active.destination }}</p>
      <div
        v-if="active.phase === 'running'"
        class="bar"
        role="progressbar"
        aria-valuemin="0"
        aria-valuemax="100"
        :aria-valuenow="active.percent ?? undefined"
        :aria-valuetext="summaryOf(active)"
      >
        <span
          class="bar-fill"
          data-progress
          :class="{ unknown: active.percent === null, stalled: active.stalled }"
          :style="active.percent !== null ? { width: `${active.percent}%` } : undefined"
        />
      </div>
    </section>

    <!-- Pressing the mouse here must not take the focus out of the search. -->
    <div :id="id" ref="list" class="list" role="listbox" aria-label="Repositories" @mousedown.prevent>
      <div
        v-for="(repository, i) in shown"
        :id="`${id}-${i}`"
        :key="repository.name"
        class="entry"
        :class="{ active: i === activeIndex, busy: isCloning(repository.name) }"
        role="option"
        :aria-selected="i === activeIndex"
        :aria-disabled="isCloning(repository.name)"
        :title="repository.description || repository.name"
        @mousemove="activeIndex = i"
        @click="start(repository.name)"
      >
        <component
          :is="isOther(repository.name) ? Globe : repository.isPrivate ? Lock : Github"
          class="icon"
          :size="16"
          aria-hidden="true"
        />
        <span class="title">
          {{ isOther(repository.name) ? `Clone “${repository.name}”` : repository.name }}
          <span class="description">{{ repository.description }}</span>
        </span>
        <span class="age">
          {{
            choosing === repository.name
              ? "Choose a folder…"
              : isCloning(repository.name)
                ? "Cloning…"
                : repository.pushedAt
                  ? shortAge(Date.parse(repository.pushedAt), now)
                  : ""
          }}
        </span>
      </div>
      <p v-if="repositories === undefined" class="note" role="status">Asking GitHub for your repositories…</p>
      <p v-else-if="shown.length === 0 && query" class="note">
        Nothing matches. Enter “owner/name” or an address to clone another one.
      </p>
      <p v-else-if="repositories === null && !query" class="note">
        Paste an address, or enter “owner/name”. To see your own repositories here, sign in with “gh auth login” in a
        terminal.
      </p>
      <p v-else-if="shown.length === 0 && !problem" class="note">You have no repositories on GitHub yet.</p>
    </div>

    <footer class="footer">
      <span class="hint">You choose the folder next.</span>
      <span class="keys" aria-hidden="true">
        <span><kbd>↑</kbd><kbd>↓</kbd> Choose</span>
        <span><kbd>↵</kbd> Clone</span>
      </span>
      <button type="button" class="back" @click="emit('close')"><kbd>esc</kbd> Back</button>
    </footer>
  </section>
</template>

<style scoped src="../../ui/list-page.css"></style>
<style scoped>
.icon {
  flex: none;
  color: var(--text-tertiary);
}

.description {
  margin-left: var(--space-2);
  color: var(--text-tertiary);
}

.entry.busy {
  color: var(--text-tertiary);
}

.clone {
  flex: none;
  margin: var(--space-2) var(--space-3) 0;
  padding: var(--space-3) 0 var(--space-2);
}

.clone-head {
  display: flex;
  align-items: center;
  gap: var(--space-2);
  min-width: 0;
  color: var(--text-secondary);
}

.clone-name {
  overflow: hidden;
  color: var(--text-primary);
  font-weight: 500;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.clone-phase {
  flex: none;
  color: var(--text-tertiary);
  font-size: 12px;
}

.action {
  flex: none;
  padding: 0 var(--space-1);
  border: 0;
  border-radius: var(--radius-small);
  background: none;
  color: var(--text-primary);
  font: inherit;
  font-size: 12px;
  font-weight: 500;
  transition: color var(--duration-fast) var(--ease-out);
}

.action:hover {
  color: var(--accent-text);
}

.action.quiet {
  color: var(--text-tertiary);
  font-weight: 400;
}

.action.quiet:hover {
  color: var(--text-primary);
}

.clone-head .action:first-of-type {
  margin-left: auto;
}

.clone-detail {
  margin: var(--space-1) 0 0;
  overflow: hidden;
  color: var(--text-secondary);
  font-size: 12px;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.clone-place {
  margin: 2px 0 0;
  overflow: hidden;
  color: var(--text-tertiary);
  font-size: 12px;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.failed {
  flex: none;
  color: var(--text-danger);
}

.done {
  flex: none;
  color: var(--text-success);
}

.cancelled {
  flex: none;
  color: var(--text-tertiary);
}

.bar {
  position: relative;
  height: 2px;
  margin-top: var(--space-2);
  overflow: hidden;
  border-radius: 1px;
  background: var(--bg-hover);
}

.bar-fill {
  display: block;
  height: 100%;
  border-radius: 1px;
  background: var(--accent);
  transition: width var(--duration-standard) var(--ease-out);
}

.bar-fill.unknown {
  width: 30%;
  animation: slide 1.2s var(--ease-out) infinite;
}

.bar-fill.stalled {
  background: var(--text-warning);
}

@keyframes slide {
  from {
    transform: translateX(-110%);
  }
  to {
    transform: translateX(340%);
  }
}
</style>
