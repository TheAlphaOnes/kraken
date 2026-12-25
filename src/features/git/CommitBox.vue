<script setup lang="ts">
import { storeToRefs } from "pinia";
import { computed, nextTick, shallowRef, useTemplateRef, watch } from "vue";
import { ArrowDown, ArrowUp, Check, ChevronDown, CircleArrowUp, Github, PenSparkle } from "reicon-vue";
import { hasMainModifier, shortcutLabel } from "../../lib/platform";
import { formatDuration } from "../../lib/age";
import { useClock } from "../../lib/clock";
import { useSettingsStore } from "../../lib/settings";
import Button from "../../ui/Button.vue";
import ContextMenu from "../../ui/ContextMenu.vue";
import { useGitStore } from "../project/git-store";
import { useProjectStore } from "../project/project-store";
import { useGithubStore } from "./github-store";
import { actionsFor, nextAction, openPullRequest, type ActionId, type State } from "./next-step";
import type { Part, Way } from "./publish-api";
import { usePublishStore } from "./publish-store";
import JoinStep from "./JoinStep.vue";
import PublishStep from "./PublishStep.vue";
import PushStep from "./PushStep.vue";
import { useSyncStore } from "./sync-store";
import UnfinishedStep from "./UnfinishedStep.vue";

/** The message for the chosen files, and the one button that does what comes next. */
const { paths, parts, agent } = defineProps<{
  paths: string[];
  /** Those of the files that are not chosen as a whole. */
  parts: Part[];
  /** The id of the agent that can write the message. */
  agent?: string;
}>();
/** A message for the agent of the chat. */
const emit = defineEmits<{ ask: [text: string] }>();

const ICONS = {
  commit: Check,
  commitAndPush: CircleArrowUp,
  push: ArrowUp,
  pull: ArrowDown,
  join: ArrowDown,
  pullRequest: Github,
  publishRepository: Github,
  setUpGithub: Github,
};

const publish = usePublishStore();
const { work, isProposing } = storeToRefs(publish);
const { head } = storeToRefs(useGitStore());
const { folder } = storeToRefs(useProjectStore());
const { sync, isUnreachable } = storeToRefs(useSyncStore());
const github = useGithubStore();
const { hub } = storeToRefs(github);
const settings = useSettingsStore();
const field = useTemplateRef<HTMLTextAreaElement>("field");

const state = computed<State>(() => ({
  head: head.value,
  sync: sync.value,
  hub: hub.value,
  picked: paths.length,
  hasMessage: work.value.message.trim() !== "",
  isUnreachable: isUnreachable.value,
}));
const next = computed(() => nextAction(state.value, settings.pushesCommits));

/** What is done at once needs no clock. */
const LONG = 3;
const now = useClock(() => work.value.doing !== null);
const seconds = computed(() => Math.floor((now.value - work.value.startedAt) / 1000));
const doingText = computed(() => {
  const { doing, isStopping } = work.value;
  if (!doing) return null;
  if (isStopping) return "Stopping…";
  return seconds.value >= LONG ? `${doing} ${formatDuration(seconds.value)}` : doing;
});

/** Waits for a yes, because it goes to the main branch. */
const asked = shallowRef<ActionId | null>(null);
const isPublishing = shallowRef(false);
const isJoining = shallowRef(false);

function start(id: ActionId) {
  const branch = head.value?.branch;
  const sends = id === "push" || id === "commitAndPush";
  // The first branch of an empty server is nobody else's.
  const open = openPullRequest(hub.value);
  if (id === "pullRequest" && open) void github.openPage(open.url);
  else if (id === "pullRequest") isProposing.value = true;
  else if (id === "publishRepository") isPublishing.value = true;
  else if (id === "join") isJoining.value = true;
  else if (id === "setUpGithub") void github.setUp();
  else if (sends && branch && branch === sync.value?.defaultBranch) asked.value = id;
  else void run(id);
}

async function run(id: ActionId, newBranch?: string) {
  asked.value = null;
  if (id === "commit") await publish.commit(paths, parts);
  else if (id === "commitAndPush") await publish.commitAndPush(paths, parts, newBranch);
  else if (id === "push") await publish.push(newBranch);
  else await publish.pull();
}

function publishRepository(name: string, isPrivate: boolean) {
  isPublishing.value = false;
  void publish.publishRepository(name, isPrivate);
}

function join(way: Way) {
  isJoining.value = false;
  void publish.join(way);
}

const main = useTemplateRef<InstanceType<typeof Button>>("main");
/** The focus goes to where the question came from. */
async function back() {
  close();
  await nextTick();
  (main.value?.$el as HTMLElement | undefined)?.focus();
}
function close() {
  asked.value = null;
  isPublishing.value = false;
  isJoining.value = false;
}
watch(folder, close);

function go() {
  if (!next.value || work.value.doing) return;
  if (next.value.reason) field.value?.focus();
  else start(next.value.id);
}

const menu = shallowRef<{ x: number; y: number } | null>(null);
const more = useTemplateRef<HTMLButtonElement>("more");
const items = computed(() =>
  actionsFor(state.value).map(({ id, label, reason }) => ({
    label,
    reason,
    icon: ICONS[id],
    run: () => {
      if (id === "commit" || id === "commitAndPush") settings.pushesCommits = id === "commitAndPush";
      start(id);
    },
  })),
);

function showMenu() {
  const place = more.value?.getBoundingClientRect();
  if (place) menu.value = { x: place.right, y: place.top };
}

function closeMenu(cancelled: boolean) {
  menu.value = null;
  if (cancelled) more.value?.focus();
}

async function write() {
  if (!agent) return;
  const text = await publish.writeMessage(agent, paths, parts);
  if (text === null || !field.value) return;
  field.value.focus();
  field.value.select();
  // Unlike a new value, this can be taken back with the keyboard.
  if (!document.execCommand("insertText", false, text)) work.value.message = text;
}

function handleKey(event: KeyboardEvent) {
  if (event.key !== "Enter" || !hasMainModifier(event) || event.isComposing) return;
  event.preventDefault();
  go();
}
</script>

<template>
  <section class="commit" aria-label="Commit">
    <p v-if="work.problem" class="text problem" role="alert">{{ work.problem }}</p>
    <p v-else-if="work.notice" class="text done" role="status">
      <span class="words">{{ work.notice.text }}</span>
      <button v-if="work.notice.undo" type="button" class="link" @click="publish.undo()">Undo</button>
      <button v-if="work.notice.url" type="button" class="link" @click="github.openPage(work.notice.url)">
        Open on GitHub
      </button>
    </p>
    <p v-if="isUnreachable && !work.doing && !work.problem" class="text done" role="status">
      <span class="words">The server did not answer, so new commits there may be missing.</span>
      <button type="button" class="link" @click="publish.pull()">Pull</button>
    </p>
    <p v-else-if="github.problem && !work.doing && !work.problem" class="text done" role="status">
      <span class="words">Could not look for the pull request: {{ publish.textOf(github.problem) }}</span>
      <button type="button" class="link" :disabled="github.isLooking" @click="github.look()">
        {{ github.isLooking ? "Asking GitHub…" : "Try again" }}
      </button>
    </p>
    <UnfinishedStep
      v-if="sync?.unfinished"
      :what="sync.unfinished"
      :conflicts="sync.conflicts"
      @ask="emit('ask', $event)"
    />
    <PushStep
      v-else-if="asked"
      :branch="head?.branch ?? ''"
      :message="asked === 'commitAndPush' ? work.message : ''"
      @push="(newBranch) => asked && run(asked, newBranch)"
      @back="back"
    />
    <PublishStep v-else-if="isPublishing" @publish="publishRepository" @back="back" />
    <JoinStep
      v-else-if="isJoining && sync && head?.branch"
      :branch="head.branch"
      :sync="sync"
      @join="join"
      @back="back"
    />
    <textarea
      v-else-if="paths.length > 0 || work.message"
      ref="field"
      v-model="work.message"
      class="message"
      rows="3"
      placeholder="What changed?"
      aria-label="Message of the commit"
      :title="`${shortcutLabel('↵')} commits`"
      @keydown="handleKey"
    />
    <div v-if="!sync?.unfinished && !asked && !isPublishing && !isJoining && (next || work.doing)" class="row">
      <button
        v-if="agent && paths.length > 0 && !work.doing"
        type="button"
        class="link write"
        :disabled="work.isWriting"
        @click="write"
      >
        <PenSparkle :size="14" aria-hidden="true" />
        <span :class="{ working: work.isWriting }" data-progress>{{
          work.isWriting ? "Writing…" : "Write a message"
        }}</span>
      </button>
      <button
        v-if="work.doing && work.canStop && !work.isStopping"
        type="button"
        class="link stop"
        @click="publish.stop()"
      >
        Stop
      </button>
      <span class="split">
        <Button
          ref="main"
          variant="primary"
          class="main"
          :disabled="work.doing !== null"
          :title="next?.reason"
          @click="go"
        >
          {{ doingText ?? next?.label }}
        </Button>
        <button
          ref="more"
          type="button"
          class="more"
          aria-label="More to do with the changes"
          aria-haspopup="menu"
          :aria-expanded="menu !== null"
          :disabled="work.doing !== null"
          @click="showMenu"
        >
          <ChevronDown :size="14" aria-hidden="true" />
        </button>
      </span>
    </div>
    <ContextMenu v-if="menu" v-bind="menu" label="Changes" :items="items" @close="closeMenu" />
  </section>
</template>

<style scoped>
.commit {
  display: grid;
  flex: none;
  gap: var(--space-2);
  padding: var(--space-2) 0 0;
  font-size: var(--text-small);
}

.message {
  width: 100%;
  min-height: 72px;
  max-height: 40vh;
  padding: var(--space-2);
  border: 0;
  border-radius: var(--radius-medium);
  outline: none;
  background: var(--bg-hover);
  color: var(--text-primary);
  font: inherit;
  line-height: 1.45;
  resize: none;
  field-sizing: content;
  transition: background-color var(--duration-fast) var(--ease-out);
}

.message:focus {
  background: var(--bg-selected);
}

.message::placeholder {
  color: var(--text-tertiary);
}

.row,
.write,
.done {
  display: flex;
  align-items: center;
  gap: 6px;
}

.stop {
  margin-left: auto;
}

.stop + .split {
  margin-left: 0;
}

.split {
  display: flex;
  gap: 1px;
  margin-left: auto;
}

.main {
  border-radius: var(--radius-medium) 0 0 var(--radius-medium);
}

.more {
  display: grid;
  place-items: center;
  width: 26px;
  padding: 0;
  border: 0;
  border-radius: 0 var(--radius-medium) var(--radius-medium) 0;
  background: var(--accent);
  color: var(--text-on-accent);
  transition: background-color var(--duration-fast) var(--ease-out);
}

.more:hover {
  background: var(--accent-hover);
}

.more:disabled {
  opacity: 0.4;
  pointer-events: none;
}

.link {
  height: 28px;
  padding: 0 var(--space-2);
  border: 0;
  border-radius: var(--radius-small);
  background: none;
  color: var(--text-secondary);
  font: inherit;
  transition: color var(--duration-fast) var(--ease-out);
}

.link:hover {
  color: var(--text-primary);
}

.link:disabled {
  color: var(--text-tertiary);
  pointer-events: none;
}

.text {
  margin: 0;
  padding-left: var(--space-2);
  color: var(--text-secondary);
}

.words {
  flex: 1;
  min-width: 0;
}

.problem {
  max-height: 160px;
  overflow-y: auto;
  color: var(--text-danger);
  white-space: pre-wrap;
  overflow-wrap: anywhere;
}

.working {
  animation: breathe 1.6s ease-in-out infinite;
}

@keyframes breathe {
  50% {
    opacity: 0.45;
  }
}
</style>
