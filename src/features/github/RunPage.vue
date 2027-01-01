<script setup lang="ts">
import { computed, onMounted, reactive, shallowRef, useTemplateRef } from "vue";
import { ArrowLeft, ChevronRight, Github } from "reicon-vue";
import { formatDuration, shortAge } from "../../lib/age";
import Button from "../../ui/Button.vue";
import IconButton from "../../ui/IconButton.vue";
import RowSkeleton from "../../ui/RowSkeleton.vue";
import { githubOf, type Job, type RunDetails, type RunPart, type RunStep } from "../git/github-api";
import { useGithubStore } from "../git/github-store";
import { beginFix, problemText } from "./begin-chat";
import RunMark from "./RunMark.vue";
import { RUN_STATES, isActive, useRunsStore, type ProjectRun } from "./runs-store";
import { useLive } from "./use-live";

/** One run of a workflow: its jobs, their steps and what they printed. */
const { run, isVisible = true } = defineProps<{ run: ProjectRun; isVisible?: boolean }>();
const emit = defineEmits<{ close: []; chat: [] }>();

const github = useGithubStore();
const store = useRunsStore();
const page = useTemplateRef<HTMLElement>("page");
const details = shallowRef<RunDetails | null>(null);
const problem = shallowRef("");
/** The list can be older than this. */
const shown = computed(() => details.value ?? run);

/** What the user chose, by the id of the job. One that failed is open from the start. */
const chosen = reactive(new Map<number, boolean>());
const isOpen = (job: Job) => chosen.get(job.id) ?? job.state === "failed";

/** GitHub needs a moment until it tells about a change that was asked for. */
const expected = shallowRef<{ step: RunStep; attempt: number; until: number } | null>(null);

/** What failed is why the user came, so its log is there without a click. Once, because they can close it. */
let hasShownFailure = false;
function showFailure({ jobs }: RunDetails) {
  const failed = jobs.find(({ state }) => state === "failed");
  if (!failed || hasShownFailure) return;
  hasShownFailure = true;
  if (!logs.has(failed.id)) void toggleLog(failed);
}

async function load() {
  try {
    const found = await githubOf(run.project).run(run.id);
    details.value = found;
    problem.value = "";
    showFailure(found);
    const { jobs: _, ...known } = found;
    store.update({ ...known, project: run.project });
    const { value } = expected;
    if (!value) return;
    const isThere = value.step === "cancel" ? !isActive(found) : isActive(found) || found.attempt > value.attempt;
    if (isThere || Date.now() > value.until) expected.value = null;
  } catch (reason) {
    problem.value = problemText(reason);
  }
}
useLive(5000, () => isVisible && (isActive(shown.value) || expected.value !== null), load);
// The arrows scroll it.
onMounted(() => {
  void load();
  page.value?.focus({ preventScroll: true });
});

const isAsking = shallowRef(false);
async function change(step: RunStep) {
  if (isAsking.value || expected.value) return;
  isAsking.value = true;
  // Its button goes, and the keys have to work on.
  page.value?.focus({ preventScroll: true });
  problem.value = "";
  try {
    await githubOf(run.project).changeRun(run.id, step);
    expected.value = { step, attempt: shown.value.attempt, until: Date.now() + 60_000 };
    if (step !== "cancel") logs.clear();
  } catch (reason) {
    problem.value = problemText(reason);
  } finally {
    isAsking.value = false;
  }
}

const isBeginning = shallowRef(false);
async function fix() {
  if (isBeginning.value) return;
  isBeginning.value = true;
  problem.value = "";
  try {
    await beginFix(run);
    emit("chat");
  } catch (reason) {
    problem.value = problemText(reason);
  } finally {
    isBeginning.value = false;
  }
}

interface Log {
  text: string;
  problem: string;
  isLoading: boolean;
}
/** By the id of the job. A run that is started again has other jobs. */
const logs = reactive(new Map<number, Log>());
async function toggleLog(job: Job) {
  if (logs.has(job.id)) return void logs.delete(job.id);
  logs.set(job.id, { text: "", problem: "", isLoading: true });
  const log: Log = { text: "", problem: "", isLoading: false };
  try {
    log.text = await githubOf(run.project).jobLog(job.id, job.state === "failed");
  } catch (reason) {
    log.problem = problemText(reason);
  }
  // The user can have closed it.
  if (logs.has(job.id)) logs.set(job.id, log);
}
/** What went wrong is at the end. */
const vShowEnd = { mounted: (element: HTMLElement) => element.scrollTo({ top: element.scrollHeight }) };

const isDone = ({ state }: RunPart) => state !== "queued" && state !== "waiting" && state !== "running";

/** Null for one that took no time yet. */
function secondsOf({ startedAt, endedAt, state }: RunPart): number | null {
  if (!startedAt || state === "skipped") return null;
  const end = endedAt ? Date.parse(endedAt) : state === "running" ? Date.now() : Number.NaN;
  const seconds = Math.round((end - Date.parse(startedAt)) / 1000);
  return seconds >= 0 ? seconds : null;
}

function timeOf(part: RunPart): string {
  const seconds = secondsOf(part);
  return seconds === null ? "" : formatDuration(seconds);
}

/** How much of the job the step took, so that the slow one stands out. */
const shareOf = (step: RunPart, job: Job) =>
  `${Math.min(100, (100 * (secondsOf(step) ?? 0)) / (secondsOf(job) || 1))}%`;

const EVENTS: Record<string, string> = {
  push: "a push",
  pull_request: "a pull request",
  schedule: "its schedule",
  workflow_dispatch: "hand",
  release: "a release",
};
const facts = computed(() => {
  const { state, title, workflow, branch, commit, event, attempt, startedAt } = shown.value;
  return [
    RUN_STATES[state],
    workflow !== title && workflow,
    `${branch} at ${commit.slice(0, 7)}`,
    `started by ${EVENTS[event] ?? event.replace(/_/g, " ")}`,
    attempt > 1 && `attempt ${attempt}`,
    shortAge(Date.parse(startedAt), Date.now()),
  ].filter((fact): fact is string => Boolean(fact));
});
</script>

<template>
  <div ref="page" class="scroll" tabindex="-1" @keydown.esc.prevent="emit('close')">
    <article class="paper" :aria-label="run.title">
      <header class="header">
        <IconButton small class="back" :icon="ArrowLeft" label="Back to the list" @click="emit('close')" />
        <span class="number">#{{ run.number }}</span>
        <IconButton small :icon="Github" label="Open on GitHub" @click="github.openPage(run.url)" />
        <Button v-if="expected?.step === 'cancel'" disabled>Cancelling…</Button>
        <Button v-else-if="expected" disabled>Starting…</Button>
        <Button v-else-if="isActive(shown)" :disabled="isAsking" @click="change('cancel')">Cancel run</Button>
        <Button v-else-if="shown.state === 'failed'" :disabled="isAsking" @click="change('failedAgain')">
          Run failed jobs again
        </Button>
        <Button v-else-if="shown.state !== 'waiting'" :disabled="isAsking" @click="change('again')">Run again</Button>
        <Button v-if="shown.state === 'failed' && !expected" variant="primary" :disabled="isBeginning" @click="fix">
          {{ isBeginning ? "Reading the logs…" : "Fix it" }}
        </Button>
      </header>
      <p v-if="problem" class="problem" role="alert">{{ problem }} <Button @click="load">Try again</Button></p>

      <div class="head">
        <h2 class="title">{{ shown.title }}</h2>
        <p class="facts">
          <RunMark :state="shown.state" />
          <span v-for="fact in facts" :key="fact">{{ fact }}</span>
        </p>
      </div>

      <RowSkeleton v-if="!details && !problem" class="asking" label="Asking GitHub" :rows="3" />
      <p v-else-if="details?.jobs.length === 0" class="quiet">
        {{
          isActive(shown) ? "No job has started yet." : "This run has no jobs. Its workflow file can have a mistake."
        }}
      </p>
      <ul v-else-if="details" class="jobs" aria-label="Jobs">
        <li v-for="job in details.jobs" :key="job.id">
          <button type="button" class="row" :aria-expanded="isOpen(job)" @click="chosen.set(job.id, !isOpen(job))">
            <RunMark :state="job.state" />
            <span class="name">{{ job.name }}</span>
            <span class="time">{{ timeOf(job) }}</span>
            <ChevronRight class="arrow" :class="{ open: isOpen(job) }" :size="14" aria-hidden="true" />
          </button>
          <div v-if="isOpen(job)" class="inside">
            <p v-for="(step, i) in job.steps" :key="i" class="step">
              <RunMark :state="step.state" />
              <span class="name">{{ step.name }}</span>
              <span class="share" aria-hidden="true"><span :style="{ width: shareOf(step, job) }" /></span>
              <span class="time">{{ timeOf(step) }}</span>
            </p>
            <Button v-if="isDone(job) && job.state !== 'skipped'" class="more" @click="toggleLog(job)">
              {{ logs.has(job.id) ? "Hide the log" : job.state === "failed" ? "Show what failed" : "Show the log" }}
            </Button>
            <p v-else-if="!isDone(job)" class="quiet more">GitHub has the log when the job is done.</p>
            <template v-if="logs.get(job.id)">
              <p v-if="logs.get(job.id)!.isLoading" class="quiet" role="status">Reading the log…</p>
              <p v-else-if="logs.get(job.id)!.problem" class="problem" role="alert">{{ logs.get(job.id)!.problem }}</p>
              <pre v-else v-show-end class="log" tabindex="0" :aria-label="`Log of ${job.name}`">{{
                logs.get(job.id)!.text || "The log is empty."
              }}</pre>
            </template>
          </div>
        </li>
      </ul>
    </article>
  </div>
</template>

<style scoped>
.scroll {
  container: center / inline-size;
  margin-top: var(--space-4);
  outline: none;
  overflow-y: auto;
  overscroll-behavior-y: contain;
}

.paper {
  display: grid;
  gap: var(--space-4);
  width: 100%;
  max-width: calc(var(--composer-width) + 2 * var(--space-3));
  margin-inline: auto;
  padding: 0 var(--space-6) calc(var(--bottom-bar-clearance) + var(--space-4));
  font-size: var(--text-small);
}

.paper > * {
  min-width: 0;
}

.header,
.facts {
  display: flex;
  align-items: center;
  gap: var(--space-2);
}

.back {
  flex: none;
  margin-left: -7px;
}

.number {
  flex: 1;
  color: var(--text-tertiary);
  font-variant-numeric: tabular-nums;
}

.title {
  margin: 0;
  font-size: var(--text-title);
  font-weight: 600;
  letter-spacing: -0.02em;
  line-height: 1.25;
  text-wrap: balance;
  user-select: text;
  -webkit-user-select: text;
}

.facts {
  flex-wrap: wrap;
  gap: var(--space-1) var(--space-3);
  margin: var(--space-2) 0 0;
  color: var(--text-secondary);
}

.asking {
  margin-inline: calc(-1 * var(--space-3));
}

.jobs {
  display: grid;
  gap: var(--space-2);
  margin: 0;
  padding: 0;
  list-style: none;
}

.jobs > li {
  min-width: 0;
  border-radius: var(--radius-large);
  background: var(--bg-hover);
}

.row,
.step {
  display: flex;
  align-items: center;
  gap: var(--space-2);
}

.row {
  width: 100%;
  height: 42px;
  padding-inline: var(--space-3);
  border: 0;
  border-radius: var(--radius-large);
  background: none;
  color: var(--text-primary);
  font: inherit;
  text-align: left;
}

.row:hover {
  background: var(--bg-hover);
}

.arrow {
  flex: none;
  color: var(--text-tertiary);
  transition: transform var(--duration-fast) var(--ease-out);
}

.arrow.open {
  transform: rotate(90deg);
}

.inside {
  padding: 0 var(--space-3) var(--space-3) 36px;
}

.step {
  height: 26px;
  margin: 0;
  color: var(--text-secondary);
}

.name {
  flex: 1;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.time {
  flex: none;
  color: var(--text-tertiary);
  font-size: 12px;
  font-variant-numeric: tabular-nums;
}

.share {
  flex: none;
  width: 72px;
  height: 3px;
  border-radius: 2px;
  background: var(--bg-hover);
}

.share > span {
  display: block;
  height: 100%;
  border-radius: inherit;
  background: var(--border-strong);
}

.step .time {
  min-width: 48px;
  text-align: right;
}

.more {
  margin-top: var(--space-2);
}

.log {
  max-height: 420px;
  margin: var(--space-3) 0 0;
  padding: var(--space-3);
  border-radius: var(--radius-medium);
  background: var(--bg-root);
  color: var(--text-secondary);
  font: 12px/1.6 var(--font-mono);
  overflow: auto;
  overscroll-behavior: contain;
  user-select: text;
  -webkit-user-select: text;
}

.quiet {
  margin-block: 0;
  color: var(--text-tertiary);
}

.quiet.more {
  margin-top: var(--space-2);
}

.problem {
  margin: 0;
  color: var(--text-danger);
}

/* In the right sidebar. */
@container center (max-width: 520px) {
  .paper {
    padding-inline: var(--space-4);
  }

  .header {
    flex-wrap: wrap;
  }

  .title {
    font-size: var(--text-heading);
  }

  .inside {
    padding-left: var(--space-3);
  }

  .share {
    display: none;
  }
}
</style>
