<script setup lang="ts">
import { storeToRefs } from "pinia";
import { computed, nextTick, shallowRef, useId, useTemplateRef } from "vue";
import { ArrowDown, ArrowUp, Check, Folder, FolderConnection } from "reicon-vue";
import { useGithubStore } from "../git/github-store";
import PullRequestChip from "../git/PullRequestChip.vue";
import { UNFINISHED } from "../git/publish-api";
import { useSyncStore } from "../git/sync-store";
import { useGitStore } from "../project/git-store";
import BranchPicker from "./BranchPicker.vue";
import { useChatsStore, type Chat } from "./chats-store";
import { usePopup } from "../../ui/use-popup";

/** Where the agent works: the folder of the project or a worktree, and the branch. */
const { chat } = defineProps<{ chat: Chat }>();
const emit = defineEmits<{ close: []; openChanges: []; add: [text: string] }>();

const chats = useChatsStore();
const git = useGitStore();
const { head } = storeToRefs(git);
const { sync } = storeToRefs(useSyncStore());
const { pullRequest } = storeToRefs(useGithubStore());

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
const fixedText = computed(() => `${chat.worktree ? "Worktree" : "Current checkout"}: ${folder.value}`);
/** Where a worktree can begin. */
const start = computed(() => head.value?.branch ?? head.value?.commit ?? "");

/** New commits here and on the server. Those of a branch that nobody has seen count too. */
const apart = computed(() => (chat.worktreeFrom || !sync.value?.remote ? null : sync.value));
const apartText = computed(() =>
  [apart.value?.ahead && `${apart.value.ahead} to push`, apart.value?.behind && `${apart.value.behind} to pull`]
    .filter(Boolean)
    .join(", "),
);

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
    <!-- Nothing to choose any more, so the icon is enough. -->
    <span
      v-if="isFixed"
      class="place"
      :class="{ worktree: chat.worktree }"
      role="img"
      :aria-label="fixedText"
      :title="fixedText"
    >
      <component :is="chat.worktree ? FolderConnection : Folder" :size="14" aria-hidden="true" />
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
      :project="chat.project"
      :folder="folder"
      :branch="chat.worktreeFrom ?? start"
      :is-base="chat.worktreeFrom !== undefined"
      :is-busy="chats.isBusy(folder)"
      @choose="chooseBranch"
      @close="emit('close')"
    />
    <button
      v-if="sync?.unfinished && !chat.worktreeFrom"
      type="button"
      class="quiet apart behind"
      title="Show it in the changes"
      @click="emit('openChanges')"
    >
      Unfinished {{ UNFINISHED[sync.unfinished] }}
    </button>
    <button
      v-if="apartText"
      type="button"
      class="quiet apart"
      :aria-label="`Commits: ${apartText}`"
      :title="`Commits: ${apartText}`"
      @click="emit('openChanges')"
    >
      <span v-if="apart?.ahead" class="count ahead"><ArrowUp :size="12" aria-hidden="true" />{{ apart.ahead }}</span>
      <span v-if="apart?.behind" class="count behind"
        ><ArrowDown :size="12" aria-hidden="true" />{{ apart.behind }}</span
      >
    </button>
    <PullRequestChip
      v-if="pullRequest && !chat.worktreeFrom"
      :pull-request="pullRequest"
      @add="emit('add', $event)"
      @close="emit('close')"
    />
  </div>
</template>

<style scoped src="../../ui/picker-menu.css"></style>
<style scoped>
.workspace {
  display: flex;
  flex: 1;
  align-items: center;
  min-width: 0;
}

.place {
  display: grid;
  flex: none;
  place-items: center;
  width: 28px;
  height: 28px;
  color: var(--text-tertiary);
}

/* Not the usual place, so it stands out a little. */
.place.worktree {
  color: var(--accent-text);
}

.apart {
  flex: none;
}

.ahead {
  color: var(--text-success);
}

.behind {
  color: var(--text-running);
}

.count {
  display: flex;
  align-items: center;
  gap: 1px;
  font-variant-numeric: tabular-nums;
}

.picker:first-child {
  flex: none;
}

.menu {
  left: 0;
  width: 200px;
  transform-origin: bottom left;
}
</style>
