<script setup lang="ts">
import { computed, nextTick, shallowRef, useId, useTemplateRef, watch } from "vue";
import { Add, Check, Cloud, Hierarchy, Magnifier } from "reicon-vue";
import { baseName } from "../project/project-store";
import { gitOf, type Branch } from "../project/git-api";
import { usePopup } from "./composer/use-popup";

/** The branch that is open, or the one where a new worktree begins. */
const { folder, branch, isBase, isBusy } = defineProps<{
  folder: string;
  branch: string;
  isBase?: boolean;
  /** An agent works in the folder, so its files must not change under it. */
  isBusy?: boolean;
}>();
const emit = defineEmits<{ choose: [branch: string]; close: [] }>();

const id = useId();
const root = useTemplateRef<HTMLElement>("root");
const field = useTemplateRef<HTMLInputElement>("field");
const list = useTemplateRef<HTMLElement>("list");
const { isOpen, open, leave, handleFocusOut } = usePopup(root, () => emit("close"));

const branches = shallowRef<Branch[]>([]);
const query = shallowRef("");
const problem = shallowRef("");
const isWorking = shallowRef(false);
const activeIndex = shallowRef(0);

type Option = Branch & { isNew?: boolean; note?: string };

const options = computed<Option[]>(() => {
  const wanted = query.value.trim();
  const found = branches.value
    .filter(({ name }) => name.toLowerCase().includes(wanted.toLowerCase()))
    .map((option) => ({
      ...option,
      // Git opens a branch in one folder only.
      note: !isBase && option.folder && option.name !== branch ? `Open in ${baseName(option.folder)}` : undefined,
    }));
  const canCreate = !isBase && wanted && !branches.value.some(({ name }) => name === wanted);
  return canCreate ? [...found, { name: wanted, isRemote: false, folder: null, isNew: true }] : found;
});
watch(query, () => (activeIndex.value = 0));
watch(activeIndex, () => list.value?.querySelector("[aria-selected=true]")?.scrollIntoView({ block: "nearest" }), {
  flush: "post",
});

const textOf = (reason: unknown) => String(reason).replace(/^Git: (error|fatal): /, "");

async function show() {
  open();
  query.value = "";
  problem.value = "";
  activeIndex.value = 0;
  await nextTick();
  field.value?.focus();
  try {
    branches.value = await gitOf(folder).branches();
  } catch (reason) {
    problem.value = textOf(reason);
  }
}

async function choose(option: Option) {
  if (isWorking.value || option.note) return;
  if (!isBase && option.name !== branch) {
    if (isBusy) {
      problem.value = "An agent works in this folder. Change the branch when it is done.";
      return;
    }
    isWorking.value = true;
    problem.value = "";
    try {
      await gitOf(folder).switch(option.name, option.isNew ?? false);
    } catch (reason) {
      problem.value = textOf(reason);
      return;
    } finally {
      isWorking.value = false;
    }
  }
  emit("choose", option.name);
  leave();
}

function handleKey(event: KeyboardEvent) {
  if (event.isComposing) return;
  const count = options.value.length;
  const step = event.key === "ArrowDown" ? 1 : event.key === "ArrowUp" ? -1 : 0;
  const option = options.value[activeIndex.value];
  if (step !== 0 && count > 0) activeIndex.value = (activeIndex.value + step + count) % count;
  else if (event.key === "Enter" && option) void choose(option);
  else return;
  event.preventDefault();
}
</script>

<template>
  <div ref="root" class="picker" @focusout="handleFocusOut" @keydown.esc.prevent="leave">
    <button
      type="button"
      class="quiet"
      aria-haspopup="listbox"
      :aria-expanded="isOpen"
      :title="isBase ? 'The branch where the worktree begins' : 'Change the branch'"
      @click="isOpen ? leave() : show()"
    >
      <Hierarchy :size="14" aria-hidden="true" />
      <span class="name">{{ isBase ? `From ${branch}` : branch }}</span>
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
            :placeholder="isBase ? 'Search branches' : 'Search or name a new branch'"
            :aria-label="isBase ? 'Search branches' : 'Search or name a new branch'"
            aria-expanded="true"
            :aria-controls="id"
            :aria-activedescendant="options.length > 0 ? `${id}-${activeIndex}` : undefined"
            autocomplete="off"
            spellcheck="false"
            @keydown="handleKey"
          />
        </label>
        <p v-if="problem" class="note problem" role="alert">{{ problem }}</p>
        <div :id="id" ref="list" class="list" role="listbox" aria-label="Branches" @mousedown.prevent>
          <div
            v-for="(option, i) in options"
            :id="`${id}-${i}`"
            :key="`${option.isNew} ${option.name}`"
            class="option"
            :class="{ active: i === activeIndex, off: option.note }"
            role="option"
            :aria-selected="i === activeIndex"
            :aria-disabled="option.note ? 'true' : undefined"
            :title="option.name"
            @mousemove="activeIndex = i"
            @click="choose(option)"
          >
            <component
              :is="option.isNew ? Add : option.isRemote ? Cloud : Hierarchy"
              class="icon"
              :size="14"
              aria-hidden="true"
            />
            <span class="name">{{ option.isNew ? `Create “${option.name}”` : option.name }}</span>
            <span v-if="option.note" class="about">{{ option.note }}</span>
            <Check v-else-if="option.name === branch" class="check" :size="14" aria-hidden="true" />
          </div>
          <p v-if="options.length === 0 && !problem" class="note">No branch has this name.</p>
        </div>
      </div>
    </Transition>
  </div>
</template>

<style scoped src="./workspace-menu.css"></style>
<style scoped>
.menu {
  right: 0;
  width: 300px;
  transform-origin: bottom right;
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
  max-height: 260px;
  overflow-y: auto;
  overscroll-behavior: contain;
}

.option.off .name {
  color: var(--text-tertiary);
}

.about {
  flex: none;
  max-width: 50%;
  margin-left: auto;
  overflow: hidden;
  color: var(--text-tertiary);
  font-size: 12px;
  text-overflow: ellipsis;
}

.problem {
  max-height: 120px;
  overflow-y: auto;
  color: var(--text-danger);
  white-space: pre-wrap;
  overflow-wrap: anywhere;
}
</style>
