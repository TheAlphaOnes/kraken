<script setup lang="ts">
import { computed, nextTick, shallowRef, useId, useTemplateRef, watch, type Component } from "vue";
import { Check, Folder, FolderConnection, Magnifier, Server } from "reicon-vue";
import { storeToRefs } from "pinia";
import ConfirmDialog from "../../ui/ConfirmDialog.vue";
import { usePopup } from "../../ui/use-popup";
import { gitOf, type KeptWorktree } from "../project/git-api";
import { useGitStore } from "../project/git-store";
import { baseName } from "../project/project-store";
import { useMachinesStore } from "../machines/machines-store";
import { useChatsStore, type Chat } from "./chats-store";

/**
 * Where the agent works: the folder of the project, a new worktree or one that is there, on this computer or on a
 * machine. Also for a chat that has begun.
 */
const { chat, start, commit } = defineProps<{
  chat: Chat;
  /** Where a worktree of an empty chat can begin. */
  start: string;
  /** What is open in the folder now. Null before the first one. */
  commit: string | null;
}>();
const emit = defineEmits<{ close: [] }>();

const chats = useChatsStore();
const machines = useMachinesStore();
const { written } = storeToRefs(useGitStore());

const id = useId();
const root = useTemplateRef<HTMLElement>("root");
const list = useTemplateRef<HTMLElement>("list");
const field = useTemplateRef<HTMLInputElement>("field");
const { isOpen, open, leave, handleFocusOut } = usePopup(root, () => emit("close"));

/** From here on the list has a search. */
const MANY = 6;

const kept = shallowRef<KeptWorktree[]>([]);
const problem = shallowRef("");
const query = shallowRef("");
const activeIndex = shallowRef(0);

const isBegun = computed(() => chat.messages.length > 0);
const folder = computed(() => chat.worktree ?? chat.project);
const machine = computed(() => machines.machineOf(chat.worktree) ?? chat.machineTo);
const label = computed(
  () => machine.value ?? (chat.worktree ? "Worktree" : chat.worktreeFrom ? "New worktree" : "Project folder"),
);
const about = computed(() => {
  const there = machine.value ? ` on ${machine.value}` : "";
  const where = chat.worktreeFrom
    ? `The first message makes a worktree${there}`
    : there
      ? `The agent works${there}. Its files are also here: ${folder.value}`
      : `${label.value}: ${folder.value}`;
  return chats.canMove(chat) ? where : `${where}\nIt can change when the agent is done.`;
});

interface Option {
  key: string;
  label: string;
  note?: string;
  title?: string;
  icon: Component;
  isChosen?: boolean;
  run: () => void;
}

const options = computed<Option[]>(() => {
  const all: Option[] = [
    {
      key: "project",
      label: "Project folder",
      title: chat.project,
      icon: Folder,
      isChosen: !chat.worktree && !chat.worktreeFrom,
      run: () => chats.moveTo(chat.id),
    },
  ];
  // A worktree begins at a commit.
  if (commit && !isBegun.value)
    all.push({
      key: "new",
      label: "New worktree",
      icon: FolderConnection,
      isChosen: chat.worktreeFrom !== undefined && !chat.machineTo,
      run: () => {
        const from = chat.worktreeFrom ?? start;
        chats.moveTo(chat.id);
        chat.worktreeFrom = from;
      },
    });
  else if (commit) {
    const files = written.value?.files ?? 0;
    const count = files === 1 ? "1 changed file" : `${files} changed files`;
    all.push({
      key: "new",
      label: "New worktree",
      icon: FolderConnection,
      run: () => void chats.moveToNew(chat.id, commit, false),
    });
    if (files > 0)
      all.push({
        key: "copy",
        label: `New worktree with ${count}`,
        title: "Copies what is not committed. This folder keeps it too.",
        icon: FolderConnection,
        run: () => void chats.moveToNew(chat.id, commit, true),
      });
  }
  for (const { path, branch, isMissing } of kept.value) {
    if (isMissing) continue;
    const others = chats.chatsIn(path).filter((other) => other.id !== chat.id).length;
    all.push({
      key: path,
      label: branch ?? baseName(path),
      note: others === 0 ? undefined : others === 1 ? "1 chat" : `${others} chats`,
      title: path,
      icon: FolderConnection,
      isChosen: chat.worktree === path && !machine.value,
      run: () => (chat.worktree === path ? void chats.moveToMachine(chat.id) : chats.moveTo(chat.id, path)),
    });
  }
  // Its files come from Git.
  return commit ? [...all, ...machineOptions(commit)] : all;
});

function machineOptions(commit: string): Option[] {
  if (machines.isInstalled !== null && machines.machines.length === 0)
    return [
      {
        key: "add",
        label: "Another computer…",
        title: "Pair a server or another computer of yours, and let the agent work there",
        icon: Server,
        run: () => (machines.page = { type: "add" }),
      },
    ];
  return machines.machines.map(({ name }) => ({
    key: `machine ${name}`,
    label: name,
    note: machines.states.get(name)?.online ? undefined : machines.stateText(name),
    title: `The agent works on ${name}. Its files come here too.`,
    icon: Server,
    isChosen: machine.value === name,
    run: () => {
      if (isBegun.value || chat.worktree) {
        if (chat.worktree) void chats.moveToMachine(chat.id, name);
        else void chats.moveToNew(chat.id, commit, (written.value?.files ?? 0) > 0, name);
        return;
      }
      const from = chat.worktreeFrom ?? start;
      chats.moveTo(chat.id);
      chat.worktreeFrom = from;
      chat.machineTo = name;
    },
  }));
}
const shown = computed(() =>
  options.value.filter(({ label }) => label.toLowerCase().includes(query.value.trim().toLowerCase())),
);
watch(query, () => (activeIndex.value = 0));
watch(activeIndex, () => list.value?.querySelector(".active")?.scrollIntoView({ block: "nearest" }), { flush: "post" });

function activateChosen() {
  const index = options.value.findIndex(({ isChosen }) => isChosen);
  activeIndex.value = Math.max(0, index);
}

async function show() {
  if (!chats.canMove(chat)) return;
  query.value = "";
  problem.value = "";
  activateChosen();
  open();
  void machines.load();
  await nextTick();
  list.value?.focus();
  try {
    kept.value = (await gitOf(chat.project).worktrees()).worktrees;
  } catch (reason) {
    problem.value = `Could not list the worktrees. ${String(reason)}`;
  }
  if (!query.value) activateChosen();
  await nextTick();
  if (isOpen.value) (field.value ?? list.value)?.focus();
}
defineExpose({ show });

/** It waits for a yes, because background tasks end with the program of the agent. */
const asked = shallowRef<Option | null>(null);
const tasks = computed(() => chats.runningTasks(chat).length);

function choose(option: Option) {
  leave();
  if (option.isChosen) return;
  if (tasks.value > 0) asked.value = option;
  else option.run();
}

function confirm() {
  asked.value?.run();
  asked.value = null;
}

function handleKey(event: KeyboardEvent) {
  if (event.isComposing) return;
  const { length } = shown.value;
  const step = event.key === "ArrowDown" ? 1 : event.key === "ArrowUp" ? -1 : 0;
  const option = shown.value[activeIndex.value];
  const isInSearch = event.target instanceof HTMLInputElement;
  if (step !== 0 && length > 0) activeIndex.value = (activeIndex.value + step + length) % length;
  else if (option && (event.key === "Enter" || (event.key === " " && !isInSearch))) choose(option);
  else return;
  event.preventDefault();
}
</script>

<template>
  <span v-if="chats.isMoving(chat.id) && !chat.isWorking" class="quiet" role="status">
    <span class="moving" data-progress>{{
      chat.worktree && !chat.worktreeFrom ? "Moving the chat…" : "Making the worktree…"
    }}</span>
  </span>
  <div v-else ref="root" class="picker" @focusout="handleFocusOut" @keydown.esc.prevent="leave">
    <button
      type="button"
      class="quiet"
      :class="{ worktree: chat.worktree }"
      aria-haspopup="listbox"
      :aria-expanded="isOpen"
      :aria-disabled="!chats.canMove(chat)"
      :aria-label="`Where the agent works. ${about}`"
      :title="about"
      @click="isOpen ? leave() : show()"
    >
      <component
        :is="machine ? Server : chat.worktree || chat.worktreeFrom ? FolderConnection : Folder"
        :size="14"
        aria-hidden="true"
      />
      <!-- The branch beside it says the rest, so a chat that has begun only has the icon. A machine is always named. -->
      <span v-if="!isBegun || machine" class="name">{{ label }}</span>
    </button>
    <Transition name="menu">
      <div v-if="isOpen" class="menu">
        <label v-if="kept.length + machines.machines.length > MANY" class="search">
          <Magnifier :size="14" aria-hidden="true" />
          <input
            ref="field"
            v-model="query"
            class="field"
            type="text"
            role="combobox"
            placeholder="Search"
            aria-label="Search worktrees and machines"
            aria-expanded="true"
            :aria-controls="id"
            :aria-activedescendant="shown.length > 0 ? `${id}-${activeIndex}` : undefined"
            autocomplete="off"
            spellcheck="false"
            @keydown="handleKey"
          />
        </label>
        <div
          :id="id"
          ref="list"
          class="list"
          role="listbox"
          tabindex="-1"
          aria-label="Where the agent works"
          :aria-activedescendant="shown.length > 0 ? `${id}-${activeIndex}` : undefined"
          @keydown="handleKey"
        >
          <div
            v-for="(option, i) in shown"
            :id="`${id}-${i}`"
            :key="option.key"
            class="option"
            :class="{ active: i === activeIndex }"
            role="option"
            :aria-selected="option.isChosen ?? false"
            :title="option.title"
            @mousemove="activeIndex = i"
            @click="choose(option)"
          >
            <component :is="option.icon" class="icon" :size="14" aria-hidden="true" />
            <span class="name">{{ option.label }}</span>
            <Check v-if="option.isChosen" class="check" :size="14" aria-hidden="true" />
            <span v-else-if="option.note" class="about">{{ option.note }}</span>
          </div>
        </div>
        <p v-if="shown.length === 0" class="note">Nothing has this name.</p>
        <p v-if="isBegun" class="note">The agent starts anew there and reads this chat first.</p>
        <p v-if="problem || machines.error" class="note problem" role="alert">{{ problem || machines.error }}</p>
      </div>
    </Transition>
    <ConfirmDialog
      v-if="asked"
      title="Move this chat?"
      confirm-label="Move it"
      @confirm="confirm"
      @cancel="asked = null"
    >
      {{ tasks === 1 ? "1 background task" : `${tasks} background tasks` }} of this chat will stop.
    </ConfirmDialog>
  </div>
</template>

<style scoped src="../../ui/picker-menu.css"></style>
<style scoped>
.picker,
.quiet {
  flex: none;
}

/* Not the usual place, so it stands out a little. */
.quiet.worktree {
  color: var(--accent-text);
}

.quiet[aria-disabled="true"]:hover {
  background: none;
}

.menu {
  left: 0;
  width: 280px;
  transform-origin: bottom left;
}

.list {
  max-height: 260px;
  overflow-y: auto;
  outline: none;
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

.about {
  flex: none;
  margin-left: auto;
  color: var(--text-tertiary);
}

.problem {
  color: var(--text-danger);
  overflow-wrap: anywhere;
}

.moving {
  animation: breathe 1.6s ease-in-out infinite;
}

@keyframes breathe {
  50% {
    opacity: 0.45;
  }
}
</style>
