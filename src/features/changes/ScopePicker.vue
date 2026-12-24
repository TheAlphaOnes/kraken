<script setup lang="ts">
import { storeToRefs } from "pinia";
import { computed, nextTick, shallowRef, useId, useTemplateRef, watch } from "vue";
import { Check, ChevronDown, Magnifier } from "reicon-vue";
import { shortAge } from "../../lib/age";
import { usePopup } from "../../ui/use-popup";
import { useGithubStore } from "../git/github-store";
import { useSyncStore } from "../git/sync-store";
import { gitOf, type Commit, type Scope } from "../project/git-api";
import { useGitStore } from "../project/git-store";
import { useProjectStore } from "../project/project-store";
import { useChangesStore } from "./changes-store";

/** What the files are compared with: the last commit, the main branch, or one of the last commits. */
const { scope, isReady, files } = storeToRefs(useChangesStore());
const { folder } = storeToRefs(useProjectStore());
const { head } = storeToRefs(useGitStore());
const { sync } = storeToRefs(useSyncStore());
const { pullRequest } = storeToRefs(useGithubStore());

const id = useId();
const root = useTemplateRef<HTMLElement>("root");
const button = useTemplateRef<HTMLElement>("button");
const field = useTemplateRef<HTMLInputElement>("field");
const list = useTemplateRef<HTMLElement>("list");
const { isOpen, open, leave, handleFocusOut } = usePopup(root, () => button.value?.focus());

const commits = shallowRef<Commit[]>([]);
/** Its repository can be of a folder above, with commits that are not about this one. */
const hasNone = shallowRef(false);
const query = shallowRef("");
const problem = shallowRef("");
const activeIndex = shallowRef(0);

interface Option {
  label: string;
  scope: Scope;
  note?: string;
  title?: string;
}

const base = computed(() => pullRequest.value?.base ?? sync.value?.defaultBranch);
const options = computed<Option[]>(() => {
  const fixed: Option[] = [{ label: "Not committed", scope: null }];
  if (base.value) {
    const isItself = base.value === head.value?.branch;
    fixed.push({
      label: isItself ? "Not pushed" : `Since “${base.value}”`,
      scope: { type: "base", base: base.value },
    });
  }
  const recent = commits.value.map(({ name, subject, author, time }) => ({
    label: subject,
    note: shortAge(time, Date.now()),
    title: `${subject}\n${author}, ${name.slice(0, 7)}`,
    scope: { type: "commit" as const, commit: name },
  }));
  const wanted = query.value.trim().toLowerCase();
  return [...fixed, ...recent].filter(({ label, title }) => (title ?? label).toLowerCase().includes(wanted));
});

const keyOf = (scope: Scope) => (scope?.type === "commit" ? scope.commit : (scope?.type ?? ""));
/** The commit can be older than the list, so its name is kept. */
const label = shallowRef("");
watch(scope, (scope) => !scope && (label.value = ""));

watch(query, () => (activeIndex.value = 0));
watch(activeIndex, () => list.value?.querySelector("[aria-selected=true]")?.scrollIntoView({ block: "nearest" }), {
  flush: "post",
});

async function show() {
  open();
  query.value = "";
  problem.value = "";
  activeIndex.value = Math.max(
    0,
    options.value.findIndex((option) => keyOf(option.scope) === keyOf(scope.value)),
  );
  await nextTick();
  field.value?.focus();
  if (!folder.value) return;
  try {
    commits.value = await gitOf(folder.value).commits();
    hasNone.value = commits.value.length === 0;
  } catch (reason) {
    problem.value = String(reason);
  }
}

function choose(option: Option) {
  if (keyOf(option.scope) !== keyOf(scope.value)) scope.value = option.scope;
  label.value = option.scope ? option.label : "";
  leave();
}

function handleKey(event: KeyboardEvent) {
  if (event.isComposing) return;
  const count = options.value.length;
  const step = event.key === "ArrowDown" ? 1 : event.key === "ArrowUp" ? -1 : 0;
  const option = options.value[activeIndex.value];
  if (step !== 0 && count > 0) activeIndex.value = (activeIndex.value + step + count) % count;
  else if (event.key === "Enter" && option) choose(option);
  else return;
  event.preventDefault();
}
</script>

<template>
  <h2 v-if="isReady && files === null" class="scope-title">Changed files</h2>
  <div v-else ref="root" class="picker" @focusout="handleFocusOut" @keydown.esc.prevent="leave">
    <button
      ref="button"
      type="button"
      class="quiet scope-title"
      aria-haspopup="listbox"
      :aria-expanded="isOpen"
      title="What the files are compared with"
      @click="isOpen ? leave() : show()"
    >
      <span class="name">{{ label || "Not committed" }}</span>
      <ChevronDown :size="12" aria-hidden="true" />
    </button>
    <Transition name="menu">
      <div v-if="isOpen" class="menu">
        <label class="search">
          <Magnifier :size="14" aria-hidden="true" />
          <input
            ref="field"
            v-model="query"
            class="field"
            type="text"
            role="combobox"
            placeholder="Search commits"
            aria-label="Search commits"
            aria-expanded="true"
            :aria-controls="id"
            :aria-activedescendant="options.length > 0 ? `${id}-${activeIndex}` : undefined"
            autocomplete="off"
            spellcheck="false"
            @keydown="handleKey"
          />
        </label>
        <p v-if="problem" class="note" role="alert">{{ problem }}</p>
        <div :id="id" ref="list" class="list" role="listbox" aria-label="Compare with" @mousedown.prevent>
          <div
            v-for="(option, i) in options"
            :id="`${id}-${i}`"
            :key="keyOf(option.scope)"
            class="option"
            :class="{ active: i === activeIndex }"
            role="option"
            :aria-selected="i === activeIndex"
            :title="option.title"
            @mousemove="activeIndex = i"
            @click="choose(option)"
          >
            <span class="name">{{ option.label }}</span>
            <Check v-if="keyOf(option.scope) === keyOf(scope)" class="check" :size="14" aria-hidden="true" />
            <span v-else-if="option.note" class="age">{{ option.note }}</span>
          </div>
          <p v-if="options.length === 0" class="note">Nothing matches your search.</p>
          <p v-else-if="hasNone" class="note">No commit has changed this folder yet.</p>
        </div>
      </div>
    </Transition>
  </div>
</template>

<style scoped src="../../ui/picker-menu.css"></style>
<style scoped>
.scope-title {
  margin: 0;
  color: var(--text-primary);
  font-size: var(--text-small);
  font-weight: 600;
}

/* The words begin where those of the list below do. */
.picker {
  margin-left: calc(-1 * var(--space-2));
}

.menu {
  top: calc(100% + var(--space-1));
  bottom: auto;
  left: 0;
  width: 256px;
  transform-origin: top left;
}

.search {
  display: flex;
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
  max-height: 360px;
  overflow-y: auto;
  overscroll-behavior: contain;
}

.age {
  flex: none;
  margin-left: auto;
  color: var(--text-tertiary);
  font-size: 12px;
}
</style>
