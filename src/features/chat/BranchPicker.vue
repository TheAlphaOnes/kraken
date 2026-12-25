<script setup lang="ts">
import { computed, nextTick, shallowRef, useId, useTemplateRef, watch } from "vue";
import { Add, Check, Cloud, Edit, FolderConnection, Github, Hierarchy, Magnifier, Trash } from "reicon-vue";
import { githubOf, type Listed } from "../git/github-api";
import { useGithubStore } from "../git/github-store";
import { useOpeningStore } from "../git/opening-store";
import { baseName } from "../project/project-store";
import { gitOf, type Branch } from "../project/git-api";
import Button from "../../ui/Button.vue";
import { usePopup } from "../../ui/use-popup";
import { useChatsStore } from "./chats-store";
import { useWorktreesStore } from "./worktrees-store";

/** The branch that is open, or the one where a new worktree begins. */
const { project, folder, branch, isBase, isBusy } = defineProps<{
  /** The path of the project. */
  project: string;
  folder: string;
  branch: string;
  isBase?: boolean;
  /** An agent works in the folder, so its files must not change under it. */
  isBusy?: boolean;
}>();
const emit = defineEmits<{ choose: [branch: string]; close: [] }>();

const chats = useChatsStore();
const worktrees = useWorktreesStore();
const opening = useOpeningStore();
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

type Option = Branch & { isNew?: boolean; note?: string; pull?: Listed; isPullSearch?: boolean; isWorktrees?: boolean };

const github = useGithubStore();
/** Those of the repository, asked for when the search begins with a `#`. */
const pulls = shallowRef<Listed[] | null>(null);
const wantsPull = computed(() => query.value.trimStart().startsWith("#"));
watch(wantsPull, async (wants) => {
  if (!wants) return;
  try {
    pulls.value = await githubOf(folder).pullRequests();
  } catch (reason) {
    problem.value = textOf(reason);
    pulls.value = [];
  }
});
const nothing = computed(() => {
  if (!wantsPull.value) return "No branch has this name.";
  return pulls.value?.length ? "No open pull request matches." : "This repository has no open pull requests.";
});
const pullOptions = computed<Option[]>(() => {
  const wanted = query.value.trim().slice(1).trim().toLowerCase();
  return (pulls.value ?? [])
    .filter(({ number, title }) => String(number).startsWith(wanted) || title.toLowerCase().includes(wanted))
    .map((pull) => ({ name: `#${pull.number} ${pull.title}`, isRemote: false, folder: null, pull }));
});

const options = computed<Option[]>(() => {
  if (wantsPull.value) return pullOptions.value;
  const wanted = query.value.trim();
  const found = branches.value
    .filter(({ name }) => name.toLowerCase().includes(wanted.toLowerCase()))
    .map((option) => ({
      ...option,
      // Git opens a branch in one folder only.
      note: !isBase && option.folder && option.name !== branch ? `Open in ${baseName(option.folder)}` : undefined,
    }));
  const canCreate = !isBase && wanted && !branches.value.some(({ name }) => name === wanted);
  const more: Option[] = canCreate ? [{ name: wanted, isRemote: false, folder: null, isNew: true }] : [];
  const search = { name: "Work on a pull request", isRemote: false, folder: null, isPullSearch: true };
  if (!wanted && github.hub?.type === "ready") more.push(search);
  if (!wanted) more.push({ name: "Worktrees of this project", isRemote: false, folder: null, isWorktrees: true });
  return [...found, ...more];
});
watch(query, () => (activeIndex.value = 0));
watch(activeIndex, () => list.value?.querySelector("[aria-selected=true]")?.scrollIntoView({ block: "nearest" }), {
  flush: "post",
});

const textOf = (reason: unknown) => String(reason).replace(/^(Git: (error|fatal)|GitHub): /, "");

/** The branch that gets another name, or goes. It stands in the place of the list. */
const step = shallowRef<{ type: "rename" | "delete"; branch: string } | null>(null);
const newName = shallowRef("");
const stepForm = useTemplateRef<HTMLFormElement>("stepForm");
const canChange = (option: Option) =>
  !isBase && !option.isRemote && !option.isNew && !option.pull && !option.isPullSearch && !option.isWorktrees;
/** Git deletes no branch that is open. */
const canDelete = (option: Option) => canChange(option) && !option.folder && option.name !== branch;

async function begin(type: "rename" | "delete", { name }: Option) {
  step.value = { type, branch: name };
  newName.value = name;
  problem.value = "";
  await nextTick();
  stepForm.value?.querySelector<HTMLElement>(type === "rename" ? "input" : "[type=submit]")?.focus();
}

async function back() {
  step.value = null;
  problem.value = "";
  await nextTick();
  field.value?.focus();
}

async function finishStep() {
  const now = step.value;
  const name = newName.value.trim();
  if (!now || isWorking.value || (now.type === "rename" && !name)) return;
  isWorking.value = true;
  problem.value = "";
  try {
    if (now.type === "delete") await gitOf(folder).deleteBranch(now.branch);
    else if (name !== now.branch) await gitOf(folder).renameBranch(now.branch, name);
    if (now.type === "rename" && now.branch === branch) emit("choose", name);
    branches.value = await gitOf(folder).branches();
    await back();
  } catch (reason) {
    problem.value = textOf(reason);
  } finally {
    isWorking.value = false;
  }
}

async function show() {
  step.value = null;
  open();
  query.value = "";
  problem.value = "";
  pulls.value = null;
  activeIndex.value = 0;
  await nextTick();
  field.value?.focus();
  try {
    branches.value = await gitOf(folder).branches();
  } catch (reason) {
    problem.value = textOf(reason);
  }
}

/** In a chat of its own, because this one belongs to another branch. */
async function openPull({ number }: Listed) {
  if (opening.now) {
    problem.value = `Pull request #${opening.now.number} is still opening. Wait until it is done.`;
    return;
  }
  // The row shows how it goes, also when the user looks at something else.
  leave();
  await opening.run({ project, number }, async () => {
    const made = await githubOf(project).checkOut(number);
    // The branch can be open in the project itself, and Git allows no second place.
    if (made.path === project) chats.create(project, true);
    else chats.createIn(project, worktrees.settle(made));
  });
}

async function choose(option: Option) {
  if (isWorking.value || option.note) return;
  if (option.isPullSearch) return void (query.value = "#");
  if (option.isWorktrees) {
    leave();
    worktrees.isOpen = true;
    return;
  }
  if (option.pull) return openPull(option.pull);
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
  else if (event.key === "F2" && option && canChange(option)) void begin("rename", option);
  else if (event.key === "Delete" && !query.value && option && canDelete(option)) void begin("delete", option);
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
        <form v-if="step" ref="stepForm" class="step" @submit.prevent="finishStep" @keydown.esc.stop.prevent="back">
          <input
            v-if="step.type === 'rename'"
            v-model="newName"
            class="field new-name"
            type="text"
            :aria-label="`New name of ${step.branch}`"
            autocomplete="off"
            spellcheck="false"
          />
          <p v-else class="note">Delete “{{ step.branch }}”? Git does it only when its commits are also elsewhere.</p>
          <p v-if="problem" class="note problem" role="alert">{{ problem }}</p>
          <div class="step-actions">
            <Button @click="back">Back</Button>
            <Button type="submit" variant="primary" :disabled="isWorking">
              {{ step.type === "rename" ? "Rename" : "Delete" }}
            </Button>
          </div>
        </form>
        <template v-else>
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
                :is="
                  option.isWorktrees
                    ? FolderConnection
                    : option.pull || option.isPullSearch
                      ? Github
                      : option.isNew
                        ? Add
                        : option.isRemote
                          ? Cloud
                          : Hierarchy
                "
                class="icon"
                :size="14"
                aria-hidden="true"
              />
              <span class="name">{{ option.isNew ? `Create “${option.name}”` : option.name }}</span>
              <span v-if="option.note || option.pull" class="about">{{ option.note ?? option.pull?.author }}</span>
              <Check v-else-if="option.name === branch" class="check" :size="14" aria-hidden="true" />
              <span v-if="i === activeIndex && canChange(option)" class="tools">
                <button
                  type="button"
                  class="tool"
                  tabindex="-1"
                  :aria-label="`Rename ${option.name}`"
                  title="Rename (F2)"
                  @click.stop="begin('rename', option)"
                >
                  <Edit :size="14" aria-hidden="true" />
                </button>
                <button
                  v-if="canDelete(option)"
                  type="button"
                  class="tool"
                  tabindex="-1"
                  :aria-label="`Delete ${option.name}`"
                  title="Delete (Delete)"
                  @click.stop="begin('delete', option)"
                >
                  <Trash :size="14" aria-hidden="true" />
                </button>
              </span>
            </div>
            <p v-if="isWorking" class="note" role="status">
              {{ wantsPull ? "Getting the branch…" : "Changing the branch…" }}
            </p>
            <p v-else-if="wantsPull && pulls === null" class="note">Asking GitHub…</p>
            <p v-else-if="options.length === 0 && !problem" class="note">
              {{ nothing }}
            </p>
          </div>
        </template>
      </div>
    </Transition>
  </div>
</template>

<style scoped src="../../ui/picker-menu.css"></style>
<style scoped>
.menu {
  left: 0;
  width: 300px;
  transform-origin: bottom left;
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

.tools {
  display: flex;
  flex: none;
  gap: var(--space-1);
  margin-left: auto;
}

.about + .tools,
.check + .tools {
  margin-left: 0;
}

.tool {
  display: grid;
  place-items: center;
  width: 20px;
  height: 20px;
  padding: 0;
  border: 0;
  background: none;
  color: var(--text-tertiary);
}

.tool:hover {
  color: var(--text-primary);
}

.step {
  padding: var(--space-1);
}

.new-name {
  width: 100%;
  height: var(--control-size);
  padding-inline: var(--space-2);
}

.step-actions {
  display: flex;
  justify-content: flex-end;
  gap: var(--space-2);
  margin-top: var(--space-2);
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
