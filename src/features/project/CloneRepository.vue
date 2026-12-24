<script setup lang="ts">
import { computed, onMounted, shallowRef, useId, useTemplateRef, watch } from "vue";
import { Github, Globe, Lock, Magnifier } from "reicon-vue";
import { shortAge } from "../../lib/age";
import { projectApi, type Repository } from "./api";
import { useProjectStore } from "./project-store";

/** The repositories of the user on GitHub, and the address of any other, to work with one here. */
const emit = defineEmits<{ close: [] }>();

const { clone } = useProjectStore();
const id = useId();
const field = useTemplateRef<HTMLInputElement>("field");
const list = useTemplateRef<HTMLElement>("list");
const query = shallowRef("");
const problem = shallowRef("");
/** Undefined until GitHub has answered, null without a login. */
const repositories = shallowRef<Repository[] | null>();
/** The one that is on its way. */
const cloning = shallowRef<string | null>(null);
const activeIndex = shallowRef(0);
const now = Date.now();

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
  if (cloning.value) return;
  cloning.value = name;
  problem.value = "";
  try {
    // The system asks for the folder first.
    if (await clone(name)) emit("close");
  } catch (reason) {
    problem.value = textOf(reason);
  } finally {
    cloning.value = null;
    field.value?.focus();
  }
}

function handleKey(event: KeyboardEvent) {
  if (event.isComposing) return;
  const count = shown.value.length;
  const step = event.key === "ArrowDown" ? 1 : event.key === "ArrowUp" ? -1 : 0;
  const active = shown.value[activeIndex.value];
  if (step !== 0 && count > 0) activeIndex.value = (activeIndex.value + step + count) % count;
  else if (event.key === "Enter" && active) void start(active.name);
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

    <!-- Pressing the mouse here must not take the focus out of the search. -->
    <div :id="id" ref="list" class="list" role="listbox" aria-label="Repositories" @mousedown.prevent>
      <div
        v-for="(repository, i) in shown"
        :id="`${id}-${i}`"
        :key="repository.name"
        class="entry"
        :class="{ active: i === activeIndex }"
        role="option"
        :aria-selected="i === activeIndex"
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
            cloning === repository.name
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
</style>
