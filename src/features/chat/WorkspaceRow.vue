<script setup lang="ts">
import { storeToRefs } from "pinia";
import { computed, shallowRef, useTemplateRef, watch } from "vue";
import { X } from "reicon-vue";
import { useChangesStore } from "../changes/changes-store";
import LineCount from "../changes/LineCount.vue";
import { useGithubStore } from "../git/github-store";
import { useOpeningStore } from "../git/opening-store";
import PullRequestChip from "../git/PullRequestChip.vue";
import { UNFINISHED } from "../git/publish-api";
import { useSyncStore } from "../git/sync-store";
import UnsharedCommits from "../git/UnsharedCommits.vue";
import { useGitStore } from "../project/git-store";
import { gitOf, type Commit } from "../project/git-api";
import { useMachinesStore } from "../machines/machines-store";
import { useTerminalsStore } from "../terminal/terminals-store";
import Button from "../../ui/Button.vue";
import ConfirmDialog from "../../ui/ConfirmDialog.vue";
import IconButton from "../../ui/IconButton.vue";
import BranchPicker from "./BranchPicker.vue";
import PlacePicker from "./PlacePicker.vue";
import { useWorktreesStore } from "./worktrees-store";
import { useChatsStore, type Chat } from "./chats-store";

/** Where the agent works: the folder of the project or a worktree, and the branch. */
const { chat } = defineProps<{ chat: Chat }>();
const emit = defineEmits<{ close: []; openChanges: []; add: [text: string] }>();

const chats = useChatsStore();
const git = useGitStore();
const changes = useChangesStore();
const { head, written } = storeToRefs(git);
const { sync } = storeToRefs(useSyncStore());
const { pullRequest } = storeToRefs(useGithubStore());

const worktrees = useWorktreesStore();
const terminals = useTerminalsStore();
const machines = useMachinesStore();
const opening = useOpeningStore();
/** Those of other projects are not shown here. */
const openingPull = computed(() => (opening.now?.project === chat.project ? opening.now : null));
const failedPull = computed(() => (opening.failed?.project === chat.project ? opening.failed : null));

const folder = computed(() => chat.worktree ?? chat.project);
/** Where a worktree can begin. */
const start = computed(() => head.value?.branch ?? head.value?.commit ?? "");

/** What is not committed yet. */
const writtenText = computed(() => {
  if (!written.value?.files || chat.worktreeFrom) return "";
  return `${written.value.files === 1 ? "1 file" : `${written.value.files} files`} not committed`;
});

/** New commits here and on the server, in words, because the lines beside them are numbers too. Those of a branch that nobody has seen count too. */
const apart = computed(() => (chat.worktreeFrom || !sync.value?.remote ? null : sync.value));

/** Without a commit, what is not committed yet. */
function openChanges(commit?: Commit) {
  changes.compare(commit ? { type: "commit", commit: commit.name } : null, commit?.subject ?? "");
  emit("openChanges");
}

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

/** Another agent works in the same folder, and this one could still go elsewhere. */
const neighbor = computed(() => {
  const isFree = !chat.worktreeFrom && chats.canMove(chat) && !worktrees.hushed.has(chat.id);
  return isFree && head.value?.commit ? chats.neighborsOf(chat)[0] : undefined;
});
const places = useTemplateRef<InstanceType<typeof PlacePicker>>("places");
/** One that has begun can take its changes along, so the user chooses in the list. */
function leaveNeighbor() {
  if (chat.messages.length > 0) void places.value?.show();
  else {
    chats.moveTo(chat.id);
    chat.worktreeFrom = start.value;
  }
}

/** The other computer on which the agent works. */
const machine = computed(() => machines.machineOf(chat.worktree));
const farNotes = computed(() => machines.notes.get(chat.worktree ?? "") ?? []);
const farProblem = computed(() => (machine.value ? machines.problems.get(chat.worktree ?? "") : undefined));
/** The reply that failed can already say why. */
const farReason = computed(() => {
  const last = chat.messages[chat.messages.length - 1];
  const isTold = last?.role === "agent" && farProblem.value && last.error?.includes(farProblem.value);
  return isTold ? "" : farProblem.value;
});
const isTrying = shallowRef(false);
/** Something can have changed there while the app was closed. */
async function bring() {
  if (chat.isWorking || isTrying.value) return;
  isTrying.value = true;
  await machines.bring(chat.worktree);
  isTrying.value = false;
}
watch(machine, (machine) => machine && void bring(), { immediate: true });
const isLeaving = shallowRef(false);
function leaveMachine() {
  isLeaving.value = false;
  void chats.moveToMachine(chat.id, undefined, true);
}

function chooseBranch(branch: string) {
  if (chat.worktreeFrom) chat.worktreeFrom = branch;
  else void git.look();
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
    <Button :disabled="isRestoring || !chats.canMove(chat)" @click="chats.moveTo(chat.id)"
      >Go on in the project folder</Button
    >
  </div>
  <div v-else-if="head" class="workspace">
    <div v-if="notes.length > 0" class="notes" role="status">
      <div>
        <p v-for="note in notes" :key="note">{{ note }}</p>
      </div>
      <IconButton small :icon="X" label="Hide" @click="worktrees.notes.delete(chat.worktree!)" />
    </div>
    <div v-if="farProblem" class="notes neighbor" role="alert">
      <p>{{ machine }} cannot be reached. The files here are from the last time. {{ farReason }}</p>
      <span class="ways">
        <button type="button" class="quiet way" :disabled="isTrying" @click="bring">
          {{ isTrying ? "Trying…" : "Try again" }}
        </button>
        <button v-if="chats.canMove(chat)" type="button" class="quiet way" @click="isLeaving = true">Go on here</button>
      </span>
    </div>
    <div v-if="farNotes.length > 0" class="notes" role="status">
      <div>
        <p v-for="note in farNotes" :key="note">{{ note }}</p>
      </div>
      <IconButton small :icon="X" label="Hide" @click="machines.notes.delete(chat.worktree!)" />
    </div>
    <ConfirmDialog
      v-if="isLeaving"
      title="Go on here?"
      confirm-label="Go on here"
      @confirm="leaveMachine"
      @cancel="isLeaving = false"
    >
      What the agent did on {{ machine }} since the last time is lost. Its folder there goes when the machine answers
      again.
    </ConfirmDialog>
    <div v-if="failedPull" class="notes" role="alert">
      <p>Pull request #{{ failedPull.number }} did not open. {{ failedPull.reason }}</p>
      <IconButton small :icon="X" label="Hide" @click="opening.failed = null" />
    </div>
    <div v-if="neighbor" class="notes neighbor" role="status">
      <p>“{{ neighbor.title }}” works in this folder too. Two agents can overwrite each other’s files.</p>
      <span class="ways">
        <button type="button" class="quiet way" @click="leaveNeighbor">Use a new worktree</button>
        <IconButton small :icon="X" label="Stay here" @click="worktrees.hushed.add(chat.id)" />
      </span>
    </div>
    <PlacePicker ref="places" :chat="chat" :start="start" :commit="head.commit" @close="emit('close')" />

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
      @click="openChanges()"
    >
      Unfinished {{ UNFINISHED[sync.unfinished] }}
    </button>
    <button v-if="written && writtenText" type="button" class="quiet apart" :title="writtenText" @click="openChanges()">
      {{ written.files === 1 ? "1 file" : `${written.files} files` }}
      <LineCount :change="written" />
    </button>
    <UnsharedCommits v-if="apart" :key="folder" :sync="apart" @show="openChanges" @close="emit('close')" />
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
/* Its parts stand in the line of the chat, so that what is above the line gets the whole width. */
.workspace {
  display: contents;
}

/* Above the line. */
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

.neighbor {
  flex-wrap: wrap;
  align-items: center;
}

.neighbor p {
  flex: 1 1 220px;
}

.ways {
  display: flex;
  flex: none;
}

.way {
  color: var(--accent-text);
}

.apart {
  flex: none;
}

.behind {
  color: var(--text-running);
}
</style>
