<script setup lang="ts">
import { computed, shallowRef, useTemplateRef } from "vue";
import { Check, CheckCircle, Edit, Github, MessageText, MinusCircle, TriangleWarning, Undo, X } from "reicon-vue";
import { usePopup } from "../../ui/use-popup";
import { useProjectStore } from "../project/project-store";
import { githubOf, type Check as PullRequestCheck, type PullRequest, type PullRequestStep } from "./github-api";
import { useGithubStore } from "./github-store";
import MergeStep from "./MergeStep.vue";
import { usePublishStore } from "./publish-store";

/** The pull request of the branch, with its checks and what to do about them. */
const { pullRequest } = defineProps<{ pullRequest: PullRequest }>();
/** A message for the agent. The user sends it. */
const emit = defineEmits<{ add: [text: string]; close: [] }>();

const { folder } = useProjectStore();
const github = useGithubStore();
const { textOf } = usePublishStore();

const root = useTemplateRef<HTMLElement>("root");
const { isOpen, open, leave, handleFocusOut } = usePopup(root, () => emit("close"));
const isMerging = shallowRef(false);
const busy = shallowRef<"failures" | "comments" | null>(null);
const problem = shallowRef("");

const ORDER = { failed: 0, running: 1, passed: 2, skipped: 3 };
const MARKS = { failed: X, running: null, passed: Check, skipped: MinusCircle };
const checks = computed(() => [...pullRequest.checks].sort((a, b) => ORDER[a.state] - ORDER[b.state]));
const count = (state: PullRequestCheck["state"]) => checks.value.filter((check) => check.state === state).length;

/** The worst thing counts, because it needs the user first. */
const state = computed(() => {
  if (pullRequest.state !== "open") return pullRequest.state;
  if (pullRequest.hasConflicts || pullRequest.review === "changesRequested" || count("failed") > 0) return "failed";
  if (count("running") > 0) return "running";
  return pullRequest.isDraft ? "draft" : "passed";
});

/** In words, the most important first. */
const facts = computed(() => {
  const { state, isDraft, hasConflicts, review, mergesItself } = pullRequest;
  if (state !== "open") return [state === "merged" ? "Merged" : "Closed"];
  return [
    isDraft && "Draft",
    mergesItself && "Merges when it is ready",
    hasConflicts && "Has conflicts",
    review === "changesRequested" && "Changes requested",
    review === "approved" && "Approved",
    review === "needed" && "Needs a review",
    count("failed") > 0 && `${count("failed")} failed`,
    count("running") > 0 && `${count("running")} running`,
    checks.value.length > 0 && count("failed") + count("running") === 0 && "Checks passed",
  ].filter((fact): fact is string => Boolean(fact));
});
const canMerge = computed(() => {
  const { state, isDraft, hasConflicts, mergesItself } = pullRequest;
  return state === "open" && !isDraft && !hasConflicts && !mergesItself;
});

async function bring(what: "failures" | "comments") {
  if (!folder || busy.value) return;
  busy.value = what;
  problem.value = "";
  try {
    const text = await githubOf(folder)[what]();
    emit("add", text);
    leave();
  } catch (reason) {
    problem.value = textOf(reason);
  } finally {
    busy.value = null;
  }
}

const STEP_ICONS = { ready: Check, draft: Edit, close: X, reopen: Undo, wait: MinusCircle };
/** What else can be done with it now. */
const steps = computed(() => {
  const { state, isDraft, mergesItself } = pullRequest;
  if (state === "merged") return [];
  if (state === "closed") return [{ id: "reopen", label: "Open it again" }] as const;
  return [
    ...(mergesItself ? ([{ id: "wait", label: "Do not merge it by itself" }] as const) : []),
    isDraft
      ? ({ id: "ready", label: "Ready for review" } as const)
      : ({ id: "draft", label: "Make it a draft" } as const),
    { id: "close", label: "Close without a merge" } as const,
  ];
});
const doing = shallowRef<PullRequestStep | null>(null);
async function change(step: PullRequestStep) {
  if (!folder || doing.value) return;
  doing.value = step;
  problem.value = "";
  try {
    await githubOf(folder).change(pullRequest.number, step);
    await github.look();
  } catch (reason) {
    problem.value = textOf(reason);
  } finally {
    doing.value = null;
  }
}

function show() {
  problem.value = "";
  isMerging.value = false;
  open();
  void github.look();
}
</script>

<template>
  <div ref="root" class="pull" @focusout="handleFocusOut" @keydown.esc.prevent="leave">
    <button
      type="button"
      class="chip"
      :aria-expanded="isOpen"
      :title="`${pullRequest.title}: ${facts.join(', ')}`"
      @click="isOpen ? leave() : show()"
    >
      <span class="dot" :class="state" data-progress />
      #{{ pullRequest.number }}
    </button>
    <Transition name="card">
      <section v-if="isOpen" class="card" :aria-label="`Pull request ${pullRequest.number}`">
        <h2 class="title">{{ pullRequest.title }}</h2>
        <p class="facts">{{ facts.join(" · ") }}</p>
        <MergeStep v-if="isMerging" :pull-request="pullRequest" @merged="isMerging = false" @back="isMerging = false" />
        <ul v-if="!isMerging && checks.length > 0" class="checks">
          <li v-for="(check, i) in checks" :key="i">
            <button type="button" class="line" :disabled="!check.url" @click="github.openPage(check.url)">
              <component :is="MARKS[check.state]" v-if="MARKS[check.state]" :class="check.state" :size="14" />
              <span v-else class="dot running" data-progress />
              <span class="name">{{ check.name }}</span>
              <span class="sr">{{ check.state }}</span>
            </button>
          </li>
        </ul>
        <div v-if="!isMerging" class="actions">
          <button v-if="count('failed') > 0" type="button" class="line" @click="bring('failures')">
            <TriangleWarning :size="14" aria-hidden="true" />
            {{ busy === "failures" ? "Reading the logs…" : "Add the failed checks to the message" }}
          </button>
          <button v-if="pullRequest.state === 'open'" type="button" class="line" @click="bring('comments')">
            <MessageText :size="14" aria-hidden="true" />
            {{ busy === "comments" ? "Reading the comments…" : "Add the comments to the message" }}
          </button>
          <button v-if="canMerge" type="button" class="line" @click="isMerging = true">
            <CheckCircle :size="14" aria-hidden="true" />
            {{ pullRequest.isBlocked ? "Merge when it is ready" : "Merge" }}
          </button>
          <button v-for="step in steps" :key="step.id" type="button" class="line" @click="change(step.id)">
            <component :is="STEP_ICONS[step.id]" :size="14" aria-hidden="true" />
            {{ doing === step.id ? "Asking GitHub…" : step.label }}
          </button>
          <button type="button" class="line" @click="github.openPage(pullRequest.url)">
            <Github :size="14" aria-hidden="true" />
            Open on GitHub
          </button>
        </div>
        <p v-if="problem" class="problem" role="alert">{{ problem }}</p>
      </section>
    </Transition>
  </div>
</template>

<style scoped>
.pull {
  position: relative;
  flex: none;
}

.chip,
.line {
  display: flex;
  align-items: center;
  gap: var(--space-2);
  height: 28px;
  padding-inline: var(--space-2);
  border: 0;
  border-radius: var(--radius-medium);
  background: none;
  color: var(--text-secondary);
  font: inherit;
  font-size: var(--text-small);
  text-align: left;
  transition:
    background-color var(--duration-fast) var(--ease-out),
    color var(--duration-fast) var(--ease-out);
}

.chip {
  gap: 6px;
  color: var(--text-tertiary);
}

.chip:is(:hover, [aria-expanded="true"]),
.line:hover {
  background: var(--bg-hover);
  color: var(--text-primary);
}

.dot {
  flex: none;
  width: 6px;
  height: 6px;
  margin-inline: 4px;
  border-radius: 50%;
  background: var(--text-tertiary);
}

.chip .dot {
  margin-inline: 0;
}

.dot.failed {
  background: var(--text-danger);
}

.dot.passed {
  background: var(--text-success);
}

.dot.merged {
  background: var(--accent);
}

.dot.running {
  background: var(--text-warning);
  animation: breathe 1.6s ease-in-out infinite;
}

@keyframes breathe {
  50% {
    opacity: 0.35;
  }
}

.card {
  position: absolute;
  right: 0;
  bottom: calc(100% + var(--space-1));
  z-index: 10;
  width: 320px;
  padding: var(--space-1);
  border-radius: var(--radius-large);
  background: var(--bg-raised);
  box-shadow: var(--shadow-overlay);
  font-size: var(--text-small);
  transform-origin: bottom right;
}

.card-enter-active,
.card-leave-active {
  transition:
    opacity var(--duration-fast) var(--ease-out),
    transform var(--duration-fast) var(--ease-out);
}

.card-enter-from,
.card-leave-to {
  opacity: 0;
  transform: translateY(4px) scale(0.98);
}

.title,
.facts {
  margin: 0;
  padding: var(--space-2) var(--space-2) 0;
  font-size: inherit;
}

.title {
  color: var(--text-primary);
  font-weight: 600;
  overflow-wrap: anywhere;
}

.facts {
  padding-block: 2px var(--space-2);
  color: var(--text-tertiary);
}

.checks {
  max-height: 200px;
  margin: 0;
  padding: 0;
  overflow-y: auto;
  list-style: none;
}

.checks + .actions {
  margin-top: var(--space-1);
  padding-top: var(--space-1);
  border-top: 1px solid var(--border-default);
}

.line {
  width: 100%;
  height: var(--control-size);
}

.line > svg {
  flex: none;
  color: var(--text-tertiary);
}

.line > .failed {
  color: var(--text-danger);
}

.line > .passed {
  color: var(--text-success);
}

.line:disabled {
  pointer-events: none;
}

.name {
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.sr {
  position: absolute;
  width: 1px;
  height: 1px;
  overflow: hidden;
  clip-path: inset(50%);
}

.problem {
  margin: 0;
  padding: var(--space-2);
  color: var(--text-danger);
  white-space: pre-wrap;
  overflow-wrap: anywhere;
}
</style>
