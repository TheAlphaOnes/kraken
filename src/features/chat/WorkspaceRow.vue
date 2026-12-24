<script setup lang="ts">
import { storeToRefs } from "pinia";
import { computed, nextTick, shallowRef, useId, useTemplateRef } from "vue";
import { Check, Folder, FolderConnection } from "reicon-vue";
import { useGitStore } from "../project/git-store";
import BranchPicker from "./BranchPicker.vue";
import { useChatsStore, type Chat } from "./chats-store";
import { usePopup } from "./composer/use-popup";

/** Where the agent works: the folder of the project or a worktree, and the branch. */
const { chat } = defineProps<{ chat: Chat }>();
const emit = defineEmits<{ close: [] }>();

const chats = useChatsStore();
const git = useGitStore();
const { head } = storeToRefs(git);

const id = useId();
const root = useTemplateRef<HTMLElement>("root");
const list = useTemplateRef<HTMLElement>("list");
const { isOpen, open, leave, handleFocusOut } = usePopup(root, () => emit("close"));

const OPTIONS = [
  { label: "Current checkout", icon: Folder, isWorktree: false },
  { label: "New worktree", icon: FolderConnection, isWorktree: true },
];
const activeIndex = shallowRef(0);
const chosen = computed(() => OPTIONS[chat.worktreeFrom ? 1 : 0]);
/** The first message decides it. */
const isFixed = computed(() => chat.messages.length > 0 || chat.worktree !== undefined);
const folder = computed(() => chat.worktree ?? chat.project);
/** Where a worktree can begin. */
const start = computed(() => head.value?.branch ?? head.value?.commit ?? "");

async function show() {
  open();
  activeIndex.value = OPTIONS.indexOf(chosen.value);
  await nextTick();
  list.value?.focus();
}

function choose({ isWorktree }: (typeof OPTIONS)[number]) {
  chat.worktreeFrom = isWorktree ? (chat.worktreeFrom ?? start.value) : undefined;
  leave();
}

function chooseBranch(branch: string) {
  if (chat.worktreeFrom) chat.worktreeFrom = branch;
  else void git.look();
}

function handleKey(event: KeyboardEvent) {
  if (event.key === "ArrowDown" || event.key === "ArrowUp") activeIndex.value = 1 - activeIndex.value;
  else if (event.key === "Enter" || event.key === " ") choose(OPTIONS[activeIndex.value]);
  else return;
  event.preventDefault();
}
</script>

<template>
  <div v-if="head" class="workspace">
    <span v-if="isFixed" class="quiet" :title="folder">
      <component :is="chat.worktree ? FolderConnection : Folder" :size="14" aria-hidden="true" />
      {{ chat.worktree ? "Worktree" : "Current checkout" }}
    </span>
    <div v-else ref="root" class="picker" @focusout="handleFocusOut" @keydown.esc.prevent="leave">
      <button
        type="button"
        class="quiet"
        aria-haspopup="listbox"
        :aria-expanded="isOpen"
        title="Where the agent works"
        @click="isOpen ? leave() : show()"
      >
        <component :is="chosen.icon" :size="14" aria-hidden="true" />
        {{ chosen.label }}
      </button>
      <Transition name="menu">
        <div
          v-if="isOpen"
          ref="list"
          class="menu"
          role="listbox"
          tabindex="-1"
          aria-label="Workspace"
          :aria-activedescendant="`${id}-${activeIndex}`"
          @keydown="handleKey"
        >
          <div
            v-for="(option, i) in OPTIONS"
            :id="`${id}-${i}`"
            :key="option.label"
            class="option"
            :class="{ active: i === activeIndex }"
            role="option"
            :aria-selected="option === chosen"
            @mousemove="activeIndex = i"
            @click="choose(option)"
          >
            <component :is="option.icon" class="icon" :size="14" aria-hidden="true" />
            {{ option.label }}
            <Check v-if="option === chosen" class="check" :size="14" aria-hidden="true" />
          </div>
        </div>
      </Transition>
    </div>

    <BranchPicker
      v-if="start"
      :folder="folder"
      :branch="chat.worktreeFrom ?? start"
      :is-base="chat.worktreeFrom !== undefined"
      :is-busy="chats.isBusy(folder)"
      @choose="chooseBranch"
      @close="emit('close')"
    />
  </div>
</template>

<style scoped src="./workspace-menu.css"></style>
<style scoped>
.workspace {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: var(--space-3);
  padding: 0 var(--space-2) var(--space-1);
}

.picker:first-child,
span.quiet {
  flex: none;
}

.menu {
  left: 0;
  width: 200px;
  transform-origin: bottom left;
}
</style>
