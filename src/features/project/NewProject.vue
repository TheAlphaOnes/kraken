<script setup lang="ts">
import { computed, onMounted, shallowRef, useId, useTemplateRef, watch } from "vue";
import { Check, Folder, FolderAdd, FolderOpen } from "reicon-vue";
import Button from "../../ui/Button.vue";
import Switch from "../../ui/Switch.vue";
import { projectApi, type Place } from "./api";
import { useProjectStore } from "./project-store";

/** Makes the folder of a new project: its name, where it goes, and whether it begins with Git. */
const emit = defineEmits<{
  close: [];
  made: [project: string];
  /** The user had a folder already, which is open now. */
  opened: [project: string];
}>();

const projects = useProjectStore();
const id = useId();
const field = useTemplateRef<HTMLInputElement>("field");
const list = useTemplateRef<HTMLElement>("list");
const name = shallowRef("");
const withGit = shallowRef(true);
/** Null until they are there. */
const places = shallowRef<Place[] | null>(null);
/** Behind the last place, it is the row that asks for another one. */
const index = shallowRef(0);
const problem = shallowRef("");
const isBusy = shallowRef(false);

const place = computed(() => places.value?.[index.value] ?? null);
const canMake = computed(() => !isBusy.value && place.value !== null && name.value.trim() !== "");
const result = computed(() => {
  if (!place.value) return "Choose where it goes.";
  const { shown } = place.value;
  // Windows has its own sign between folders.
  const sign = shown.includes("\\") ? "\\" : "/";
  return `${shown}${shown.endsWith(sign) ? "" : sign}${name.value.trim() || "…"}`;
});

async function attempt(work: () => Promise<void>) {
  if (isBusy.value) return;
  isBusy.value = true;
  problem.value = "";
  try {
    await work();
  } catch (reason) {
    problem.value = String(reason);
  } finally {
    isBusy.value = false;
  }
}

const choosePlace = () =>
  attempt(async () => {
    const chosen = await projectApi.choosePlace();
    if (chosen) {
      places.value = [chosen, ...(places.value ?? []).filter(({ path }) => path !== chosen.path)];
      index.value = 0;
    }
    field.value?.focus();
  });

const make = () =>
  attempt(async () => {
    if (!place.value) return;
    emit("made", await projects.begin(place.value.path, name.value, withGit.value));
  });

const openFolder = () =>
  attempt(async () => {
    const opened = await projects.choose();
    if (opened) emit("opened", opened);
    else problem.value = projects.error ?? "";
  });

function handleKey(event: KeyboardEvent) {
  if (event.isComposing) return;
  const count = (places.value?.length ?? 0) + 1;
  const step = event.key === "ArrowDown" ? 1 : event.key === "ArrowUp" ? -1 : 0;
  if (step !== 0) index.value = (index.value + step + count) % count;
  else if (event.key !== "Enter") return;
  else if (!place.value) void choosePlace();
  else if (canMake.value) void make();
  event.preventDefault();
}

watch([name, index], () => (problem.value = ""));
watch(index, () => list.value?.querySelector("[aria-selected=true]")?.scrollIntoView({ block: "nearest" }), {
  flush: "post",
});

onMounted(async () => {
  field.value?.focus({ preventScroll: true });
  try {
    places.value = await projectApi.places();
  } catch (reason) {
    places.value = [];
    problem.value = `Could not list where it can go. ${String(reason)}`;
  }
});
</script>

<template>
  <section class="page" aria-label="Create an empty project" :aria-busy="isBusy" @keydown.esc.prevent="emit('close')">
    <label class="search">
      <FolderAdd :size="16" aria-hidden="true" />
      <input
        ref="field"
        v-model="name"
        class="field"
        type="text"
        role="combobox"
        placeholder="Name of the new, empty project"
        aria-label="Name of the new project, which is also its folder"
        aria-expanded="true"
        :aria-controls="id"
        :aria-activedescendant="places ? `${id}-${index}` : undefined"
        maxlength="100"
        autocapitalize="off"
        autocomplete="off"
        spellcheck="false"
        @keydown="handleKey"
      />
    </label>

    <p class="other">
      This makes a new folder. Is your code already on this computer?
      <button type="button" class="open" :disabled="isBusy" @click="openFolder">Open its folder</button>
    </p>

    <!-- Pressing the mouse here must not take the focus out of the name. -->
    <div :id="id" ref="list" class="list" role="listbox" aria-label="Where it goes" @mousedown.prevent>
      <p class="group" role="presentation">Where it goes</p>
      <template v-if="places">
        <div
          v-for="({ path, name: folder, shown }, i) in places"
          :id="`${id}-${i}`"
          :key="path"
          class="entry"
          :class="{ active: i === index }"
          role="option"
          :aria-selected="i === index"
          :title="path"
          @click="index = i"
        >
          <Folder class="icon" :size="16" aria-hidden="true" />
          <span class="title">
            {{ folder }}
            <span class="path">{{ shown }}</span>
          </span>
          <Check v-if="i === index" class="icon" :size="14" aria-hidden="true" />
        </div>
        <div
          :id="`${id}-${places.length}`"
          class="entry"
          :class="{ active: index === places.length }"
          role="option"
          :aria-selected="index === places.length"
          @click="choosePlace"
        >
          <FolderOpen class="icon" :size="16" aria-hidden="true" />
          <span class="title">{{ places.length > 0 ? "Another folder…" : "Choose a folder…" }}</span>
        </div>
      </template>
    </div>

    <label class="git">
      <span class="about">
        Start with Git
        <span class="path">Keeps a history, so that you see each change and can go back.</span>
      </span>
      <Switch v-model="withGit" aria-label="Start with Git" />
    </label>

    <div class="end">
      <p v-if="problem" class="result problem" role="alert">{{ problem }}</p>
      <p v-else class="result" :title="result">{{ result }}</p>
      <Button variant="primary" :disabled="!canMake" @click="make">Create project</Button>
    </div>

    <footer class="footer">
      <span class="hint">It opens with a new chat.</span>
      <span class="keys" aria-hidden="true">
        <span><kbd>↑</kbd><kbd>↓</kbd> Where</span>
        <span><kbd>↵</kbd> {{ place ? "Create" : "Choose a folder" }}</span>
      </span>
      <button type="button" class="back" @click="emit('close')"><kbd>esc</kbd> Back</button>
    </footer>
  </section>
</template>

<style scoped src="../../ui/list-page.css"></style>
<style scoped>
/* What comes after the places stays with them. */
.list {
  flex: 0 1 auto;
}

.other {
  flex: none;
  margin: 0;
  padding: var(--space-2) var(--space-3);
  color: var(--text-secondary);
}

.open {
  padding: 0;
  border: 0;
  background: none;
  color: var(--accent-text);
  font: inherit;
  cursor: pointer;
}

.open:hover {
  text-decoration: underline;
}

.group {
  margin: 0;
  padding: var(--space-2) var(--space-3) var(--space-1);
  color: var(--text-tertiary);
  font-size: 12px;
}

.entry:not(.active):hover {
  background: var(--bg-hover);
}

.icon {
  flex: none;
}

.path {
  margin-left: var(--space-2);
  color: var(--text-tertiary);
}

.git,
.end {
  display: flex;
  flex: none;
  align-items: center;
  gap: var(--space-4);
  padding-inline: var(--space-3);
}

.git {
  min-height: 40px;
  margin-top: var(--space-4);
  color: var(--text-secondary);
}

.about,
.result {
  flex: 1;
  min-width: 0;
}

.end {
  margin-top: var(--space-4);
}

.result {
  margin: 0;
  overflow: hidden;
  color: var(--text-secondary);
  text-overflow: ellipsis;
  white-space: nowrap;
}

.result.problem {
  color: var(--text-danger);
  white-space: normal;
}

.footer {
  margin-top: auto;
}
</style>
