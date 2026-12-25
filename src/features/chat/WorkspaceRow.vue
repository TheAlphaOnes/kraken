<script setup lang="ts">
import { storeToRefs } from "pinia";
import { computed, nextTick, shallowRef, useId, useTemplateRef, watch } from "vue";
import { Check, Folder, FolderConnection, X } from "reicon-vue";
import LineCount from "../changes/LineCount.vue";
import { useGithubStore } from "../git/github-store";
import { useOpeningStore } from "../git/opening-store";
import PullRequestChip from "../git/PullRequestChip.vue";
import { UNFINISHED } from "../git/publish-api";
import { useSyncStore } from "../git/sync-store";
import { useGitStore } from "../project/git-store";
import { gitOf } from "../project/git-api";
import { useTerminalsStore } from "../terminal/terminals-store";
import Button from "../../ui/Button.vue";
import IconButton from "../../ui/IconButton.vue";
import BranchPicker from "./BranchPicker.vue";
import { useWorktreesStore } from "./worktrees-store";
import { useChatsStore, type Chat } from "./chats-store";
import { usePopup } from "../../ui/use-popup";

/** Where the agent works: the folder of the project or a worktree, and the branch. */
const { chat } = defineProps<{ chat: Chat }>();
const emit = defineEmits<{ close: []; openChanges: []; add: [text: string] }>();

const chats = useChatsStore();
const git = useGitStore();
const { head, written } = storeToRefs(git);
const { sync } = storeToRefs(useSyncStore());
const { pullRequest } = storeToRefs(useGithubStore());

const worktrees = useWorktreesStore();
const terminals = useTerminalsStore();
const opening = useOpeningStore();
/** Those of other projects are not shown here. */
const openingPull = computed(() => (opening.now?.project === chat.project ? opening.now : null));
const failedPull = computed(() => (opening.failed?.project === chat.project ? opening.failed : null));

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

/** What is not committed yet. */
const writtenText = computed(() => {
  if (!written.value?.files || chat.worktreeFrom) return "";
  return `${written.value.files === 1 ? "1 file" : `${written.value.files} files`} not committed`;
});

/** New commits here and on the server, in words, because the lines beside them are numbers too. Those of a branch that nobody has seen count too. */
const apart = computed(() => (chat.worktreeFrom || !sync.value?.remote ? null : sync.value));
const apartText = computed(() =>
  [apart.value?.ahead && `${apart.value.ahead} to push`, apart.value?.behind && `${apart.value.behind} to pull`]
    .filter(Boolean)
    .join(", "),
);

/** Somebody deleted the worktree of the chat. */
const gone = shallowRef<{ branch: string | null } | null>(null);
const problem = shallowRef("");
const isRestoring = shallowRef(false);
async function lookForWorktree() {
  const { project, worktree } = chat;
  // Its branch can be read, so it is there.
  if (!worktree || head.value) return void (gone.value = null);
  try {
    gone.value = await gitOf(project).goneWorktree(worktree);
  } catch (reason) {
    problem.value = String(reason);
  }
}
watch([() => chat.worktree, head], lookForWorktree, { immediate: true });

async function restore() {
  if (!chat.worktree || isRestoring.value) return;
  isRestoring.value = true;
  problem.value = "";
  try {
    await worktrees.restore(chat.project, chat.worktree);
    emit("close");
  } catch (reason) {
    problem.value = String(reason).replace(/^Git: ((error|fatal): )?/, "");
  } finally {
    isRestoring.value = false;
  }
}

/** What did not go as expected when the worktree was made. */
const notes = computed(() => worktrees.notes.get(chat.worktree ?? "") ?? []);
const setup = computed(() => terminals.running.get(chat.worktree ?? ""));
const failedSetup = computed(() => terminals.failed.get(chat.worktree ?? ""));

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
  <div v-if="gone" class="gone" role="alert">
    <p class="words">
      {{ gone.branch ? "The worktree of this chat is gone." : "The worktree of this chat and its branch are gone." }}
      <span v-if="problem" class="problem">{{ problem }}</span>
    </p>
    <Button v-if="gone.branch" variant="primary" :disabled="isRestoring" @click="restore">
      {{ isRestoring ? "Making it…" : "Make it again" }}
    </Button>
    <Button :disabled="isRestoring" @click="chats.leaveWorktree(chat.id)">Go on in the project folder</Button>
  </div>
  <div v-else-if="head" class="workspace">
    <div v-if="notes.length > 0" class="notes" role="status">
      <div>
        <p v-for="note in notes" :key="note">{{ note }}</p>
      </div>
      <IconButton small :icon="X" label="Hide" @click="worktrees.notes.delete(chat.worktree!)" />
    </div>
    <div v-if="failedPull" class="notes" role="alert">
      <p>Pull request #{{ failedPull.number }} did not open. {{ failedPull.reason }}</p>
      <IconButton small :icon="X" label="Hide" @click="opening.failed = null" />
    </div>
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
      v-if="written && writtenText"
      type="button"
      class="quiet apart"
      :title="writtenText"
      @click="emit('openChanges')"
    >
      {{ written.files === 1 ? "1 file" : `${written.files} files` }}
      <LineCount :change="written" />
    </button>
    <button
      v-if="apartText"
      type="button"
      class="quiet apart"
      :aria-label="`Commits: ${apartText}`"
      :title="`Commits: ${apartText}`"
      @click="emit('openChanges')"
    >
      {{ apartText }}
    </button>
    <span v-if="openingPull" class="opening" role="status">
      <span class="working" data-progress>{{
        opening.isStopping ? "Stopping…" : `Opening pull request #${openingPull.number}…`
      }}</span>
      <button v-if="!opening.isStopping" type="button" class="quiet" @click="opening.stop()">Stop</button>
    </span>
    <button
      v-if="failedSetup !== undefined"
      type="button"
      class="quiet apart setup-failed"
      title="The command for a new worktree failed. Show it in the terminal"
      @click="terminals.show(failedSetup)"
    >
      Setup failed
    </button>
    <button
      v-else-if="setup !== undefined"
      type="button"
      class="quiet apart setup"
      title="Show it in the terminal"
      @click="terminals.show(setup)"
    >
      <span data-progress>Setting up…</span>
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
  flex-wrap: wrap;
  align-items: center;
  min-width: 0;
}

/* Above the row. */
.notes {
  display: flex;
  flex: none;
  align-items: start;
  justify-content: space-between;
  gap: var(--space-2);
  width: 100%;
  max-height: 120px;
  padding: 0 0 var(--space-1) var(--space-2);
  overflow-y: auto;
  color: var(--text-secondary);
  font-size: var(--text-small);
  overflow-wrap: anywhere;
}

.notes p,
.words {
  margin: 0;
}

.gone {
  --control-size: 28px;
  --hit-target: 28px;
  display: flex;
  flex: 1;
  flex-wrap: wrap;
  align-items: center;
  gap: var(--space-2);
  padding: 0 0 var(--space-1) var(--space-1);
  font-size: var(--text-small);
}

.words {
  flex: 1 1 220px;
  color: var(--text-secondary);
}

.problem {
  display: block;
  color: var(--text-danger);
  overflow-wrap: anywhere;
}

.opening {
  display: flex;
  align-items: center;
  padding-left: var(--space-2);
  color: var(--text-secondary);
}

.setup-failed {
  color: var(--text-danger);
}

.working,
.setup > span {
  animation: breathe 1.6s ease-in-out infinite;
}

@keyframes breathe {
  50% {
    opacity: 0.45;
  }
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

.behind {
  color: var(--text-running);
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
