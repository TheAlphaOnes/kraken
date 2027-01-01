<script setup lang="ts">
import { computed, onMounted, shallowRef, useTemplateRef } from "vue";
import {
  ArrowLeft,
  Check,
  CheckCircle,
  ChevronRight,
  Clock,
  Github,
  Hierarchy,
  MinusCircle,
  TriangleWarning,
  X,
} from "reicon-vue";
import { shortAge } from "../../lib/age";
import { hasMainModifier } from "../../lib/platform";
import Button from "../../ui/Button.vue";
import IconButton from "../../ui/IconButton.vue";
import RowSkeleton from "../../ui/RowSkeleton.vue";
import MarkdownText from "../../ui/markdown/MarkdownText.vue";
import type { PageActions } from "../../ui/markdown/render";
import { githubOf, type ItemDetails } from "../git/github-api";
import { useGithubStore } from "../git/github-store";
import { WORK_LABELS, problemText, type Work } from "./begin-chat";
import ItemMark from "./ItemMark.vue";
import { useItemsStore, type ProjectItem } from "./items-store";

/** One pull request or issue: what it says, its checks and what people wrote. */
const { item, isOpening, problem } = defineProps<{ item: ProjectItem; isOpening: boolean; problem: string }>();
const emit = defineEmits<{ close: []; begin: [work: Work] }>();

const github = useGithubStore();
const store = useItemsStore();
const page = useTemplateRef<HTMLElement>("page");

const details = shallowRef<ItemDetails | null>(null);
const loadProblem = shallowRef("");
async function load() {
  loadProblem.value = "";
  try {
    details.value = await githubOf(item.project).read(item.kind, item.number);
  } catch (reason) {
    loadProblem.value = problemText(reason);
  }
}
void load();
// The arrows scroll it.
onMounted(() => page.value?.focus({ preventScroll: true }));

/** The list can be older than this. */
const shown = computed(() => details.value ?? item);
const pull = computed(() => details.value?.pullRequest ?? null);

const ORDER = { failed: 0, running: 1, passed: 2, skipped: 3 };
const MARKS = { failed: X, running: null, passed: Check, skipped: MinusCircle };
const checks = computed(() => [...(pull.value?.checks ?? [])].sort((a, b) => ORDER[a.state] - ORDER[b.state]));

const STATES = { open: "Open", draft: "Draft", merged: "Merged", closed: "Closed" };
const REVIEWS = { approved: "Approved", changesRequested: "Changes requested", needed: "Needs a review" };
const facts = computed(() => {
  const { state, author } = shown.value;
  return [STATES[state], author && `by ${author}`].filter((fact): fact is string => Boolean(fact));
});

const countOf = (state: keyof typeof ORDER) => checks.value.filter((check) => check.state === state).length;
/** What is good already is folded, so that a long list of checks does not hide the one that failed. */
const showsPassed = shallowRef(false);
const open = computed(() => checks.value.filter(({ state }) => state === "failed" || state === "running"));
const settled = computed(() => checks.value.filter(({ state }) => state === "passed" || state === "skipped"));

const settledText = computed(() => {
  const [passed, skipped] = [countOf("passed"), countOf("skipped")];
  return [passed && (passed === 1 ? "1 check passed" : `${passed} checks passed`), skipped && `${skipped} skipped`]
    .filter(Boolean)
    .join(", ");
});

/** Whether it can be merged, and what stands in the way, in one line. */
const standing = computed(() => {
  if (!pull.value || shown.value.state === "merged" || shown.value.state === "closed") return null;
  const failed = countOf("failed");
  const reasons = [
    failed > 0 && (failed === 1 ? "1 check failed" : `${failed} checks failed`),
    pull.value.hasConflicts && "it has conflicts",
    pull.value.review === "changesRequested" && "changes were requested",
  ].filter(Boolean);
  if (reasons.length > 0) return { tone: "failed", icon: TriangleWarning, title: "Not ready to merge", text: reasons };
  const waits = [
    countOf("running") > 0 && "checks are running",
    pull.value.review === "needed" && "it needs a review",
    shown.value.state === "draft" && "it is a draft",
    pull.value.isBlocked && "the rules of the repository do not allow it yet",
  ].filter(Boolean);
  if (waits.length > 0) return { tone: "waits", icon: Clock, title: "Not ready yet", text: waits };
  return { tone: "passed", icon: CheckCircle, title: "Ready to merge", text: [] };
});

/** The next thing that an agent can do with it. */
const next = computed((): Work | null => {
  if (item.kind === "issue") return "issue";
  const { state } = shown.value;
  if (!pull.value || state === "merged" || state === "closed") return null;
  if (item.why === "review") return "review";
  if (checks.value[0]?.state === "failed") return "failed";
  if (pull.value.hasConflicts) return "conflicts";
  if (pull.value.review === "changesRequested") return "changes";
  return "review";
});

const actions: PageActions = {
  // An address without a server is one of GitHub.
  open: (address) => void github.openPage(new URL(address, item.url).href),
  check: () => {},
  picture: () => Promise.reject(new Error("Open it on GitHub to see this picture.")),
};

const comment = shallowRef(store.unsent.get(item.url) ?? "");
const isSending = shallowRef(false);
const commentProblem = shallowRef("");
function keep(text: string) {
  comment.value = text;
  store.unsent.set(item.url, text);
}
async function send() {
  if (!comment.value.trim() || isSending.value) return;
  isSending.value = true;
  commentProblem.value = "";
  try {
    await githubOf(item.project).comment(item.kind, item.number, comment.value);
    keep("");
    await load();
  } catch (reason) {
    commentProblem.value = problemText(reason);
  } finally {
    isSending.value = false;
  }
}
const ageOf = (time: string) => shortAge(Date.parse(time), Date.now());
</script>

<template>
  <div ref="page" class="scroll" tabindex="-1" @keydown.esc.prevent="emit('close')">
    <article class="paper" :aria-label="item.title">
      <header class="header">
        <IconButton small class="back" :icon="ArrowLeft" label="Back to the list" @click="emit('close')" />
        <span class="number">#{{ item.number }}</span>
        <IconButton class="web" small :icon="Github" label="Open on GitHub" @click="github.openPage(item.url)" />
        <Button v-if="item.kind === 'pullRequest'" :disabled="isOpening" @click="emit('begin', 'open')">
          {{ WORK_LABELS.open }}
        </Button>
        <Button v-if="next" variant="primary" :disabled="isOpening" @click="emit('begin', next)">
          {{ isOpening ? "Opening…" : WORK_LABELS[next] }}
        </Button>
      </header>
      <p v-if="problem" class="problem" role="alert">{{ problem }}</p>

      <div class="head">
        <h2 class="title">{{ shown.title }}</h2>
        <p class="facts">
          <ItemMark :item="shown" />
          <span v-for="fact in facts" :key="fact">{{ fact }}</span>
          <template v-if="pull && details">
            <span class="branch"
              ><Hierarchy :size="12" aria-hidden="true" />{{ details.branch }} → {{ pull.base }}</span
            >
            <span v-if="pull && details" class="size">
              <span class="added">+{{ details.additions }}</span>
              <span class="removed">−{{ details.deletions }}</span> in
              {{ details.files === 1 ? "1 file" : `${details.files} files` }}
            </span>
          </template>
          <span v-for="label in shown.labels" :key="label" class="tag">{{ label }}</span>
        </p>
      </div>

      <p v-if="loadProblem" class="problem" role="alert">{{ loadProblem }} <Button @click="load">Try again</Button></p>
      <RowSkeleton v-else-if="!details" class="waiting" label="Asking GitHub" :rows="3" />
      <template v-else>
        <section v-if="standing || checks.length > 0" class="standing" aria-label="How it stands">
          <p v-if="standing" class="verdict">
            <component :is="standing.icon" :class="standing.tone" :size="18" aria-hidden="true" />
            <span
              ><strong>{{ standing.title }}</strong>
              <span v-if="standing.text.length > 0" class="because">because {{ standing.text.join(", ") }}</span></span
            >
          </p>
          <ul v-if="checks.length > 0" class="checks">
            <li v-for="(check, i) in showsPassed ? checks : open" :key="i">
              <button type="button" class="check" :disabled="!check.url" @click="github.openPage(check.url)">
                <component :is="MARKS[check.state]" v-if="MARKS[check.state]" :class="check.state" :size="14" />
                <span v-else class="dot" data-progress />
                <span class="name">{{ check.name }}</span>
                <span class="quiet">{{ check.state }}</span>
              </button>
            </li>
            <li v-if="settled.length > 0">
              <button type="button" class="check fold" :aria-expanded="showsPassed" @click="showsPassed = !showsPassed">
                <ChevronRight class="arrow" :class="{ turned: showsPassed }" :size="14" aria-hidden="true" />
                <span class="name">{{ showsPassed ? "Show less" : settledText }}</span>
              </button>
            </li>
          </ul>
        </section>

        <MarkdownText v-if="details.body" class="text" :source="details.body" :page="actions" />
        <p v-else class="quiet">No description.</p>

        <section>
          <h3 class="part">{{ details.remarks.length > 0 ? "Comments" : "No comments yet" }}</h3>
          <div v-for="(remark, i) in details.remarks" :key="i" class="remark">
            <span class="initial" aria-hidden="true">{{ (remark.author || "?").charAt(0).toUpperCase() }}</span>
            <div class="said">
              <p class="who">
                <strong>{{ remark.author || "Somebody" }}</strong>
                <span v-if="remark.verdict" :class="remark.verdict">{{ REVIEWS[remark.verdict] }}</span>
                <span class="quiet">{{ ageOf(remark.writtenAt) }}</span>
              </p>
              <MarkdownText v-if="remark.body" class="text" :source="remark.body" :page="actions" />
            </div>
          </div>
          <div class="write">
            <textarea
              :value="comment"
              class="comment"
              rows="2"
              placeholder="Write a comment"
              aria-label="Comment"
              :readonly="isSending"
              @input="keep(($event.target as HTMLTextAreaElement).value)"
              @keydown.enter="hasMainModifier($event) && ($event.preventDefault(), send())"
            />
            <Button :disabled="!comment.trim() || isSending" @click="send">
              {{ isSending ? "Sending…" : "Comment on GitHub" }}
            </Button>
          </div>
          <p v-if="commentProblem" class="problem" role="alert">{{ commentProblem }}</p>
        </section>
      </template>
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
.facts,
.who {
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
}

.title,
.text {
  user-select: text;
  -webkit-user-select: text;
}

.facts {
  flex-wrap: wrap;
  gap: var(--space-1) var(--space-3);
  margin: var(--space-2) 0 0;
  color: var(--text-secondary);
}

.removed {
  margin-left: var(--space-1);
}

.size {
  color: var(--text-tertiary);
  font-variant-numeric: tabular-nums;
}

.added,
.passed,
.approved {
  color: var(--text-success);
}

.removed,
.failed {
  color: var(--text-danger);
}

.changesRequested {
  color: var(--text-warning);
}

.text {
  color: var(--text-secondary);
  font-size: 14px;
}

/* What others wrote cannot be checked here. */
.text :deep(.check) {
  pointer-events: none;
}

/* The page has a title of its own. */
.text :deep(:is(h1, h2, h3)) {
  color: var(--text-primary);
  font-size: 15px;
}

.branch {
  display: inline-flex;
  align-items: center;
  gap: var(--space-1);
  min-width: 0;
  color: var(--text-secondary);
  font: 12px var(--font-mono);
  overflow-wrap: anywhere;
}

.tag {
  padding: 0 6px;
  border-radius: var(--radius-small);
  background: var(--bg-selected);
  font-size: 12px;
  line-height: 18px;
}

.waiting {
  margin-inline: calc(-1 * var(--space-3));
}

.standing {
  display: grid;
  gap: var(--space-1);
  padding: var(--space-2);
  border-radius: var(--radius-large);
  background: var(--bg-hover);
}

.verdict {
  display: flex;
  align-items: center;
  gap: var(--space-2);
  margin: 0;
  padding: var(--space-1) var(--space-2);
  line-height: 1.5;
}

.verdict > svg {
  flex: none;
  margin-left: -2px;
}

.verdict strong {
  font-weight: 600;
}

.because {
  margin-left: var(--space-1);
  color: var(--text-secondary);
}

.waits {
  color: var(--text-warning);
}

.part {
  margin: var(--space-3) 0 var(--space-2);
  color: var(--text-tertiary);
  font-size: 12px;
  font-weight: 500;
}

.checks {
  margin: 0;
  padding: 0;
  list-style: none;
}

.check {
  display: flex;
  align-items: center;
  gap: var(--space-2);
  width: 100%;
  height: 30px;
  padding-inline: var(--space-2);
  border: 0;
  border-radius: var(--radius-medium);
  background: none;
  color: var(--text-secondary);
  font: inherit;
  text-align: left;
}

.check:hover {
  background: var(--bg-hover);
}

.name {
  flex: 1;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.dot {
  width: 6px;
  height: 6px;
  margin-inline: 4px;
  border-radius: 50%;
  background: var(--text-warning);
  animation: breathe 1.6s ease-in-out infinite;
}

.fold {
  color: var(--text-tertiary);
}

.arrow {
  flex: none;
  transition: transform var(--duration-fast) var(--ease-out);
}

.arrow.turned {
  transform: rotate(90deg);
}

/* A line runs from one to the next, down to the box for the answer. */
.remark {
  position: relative;
  display: flex;
  gap: var(--space-3);
  padding-bottom: var(--space-4);
}

.remark::before {
  content: "";
  position: absolute;
  top: 32px;
  bottom: 4px;
  left: 13px;
  width: 1px;
  background: var(--border-default);
}

.initial {
  display: grid;
  flex: none;
  place-items: center;
  width: 27px;
  height: 27px;
  border-radius: 50%;
  background: var(--bg-selected);
  color: var(--text-secondary);
  font-size: 12px;
  font-weight: 600;
}

.said {
  display: grid;
  flex: 1;
  gap: var(--space-1);
  min-width: 0;
  padding-top: 4px;
}

.who {
  margin: 0;
}

.quiet {
  margin: 0;
  color: var(--text-tertiary);
}

.write {
  display: grid;
  justify-items: end;
  gap: var(--space-2);
  margin-top: var(--space-2);
}

.comment {
  width: 100%;
  min-height: 64px;
  padding: var(--space-3);
  border: 0;
  border-radius: var(--radius-medium);
  background: var(--bg-hover);
  color: var(--text-primary);
  font: inherit;
  line-height: 1.5;
  resize: none;
  field-sizing: content;
}

.comment::placeholder {
  color: var(--text-tertiary);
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
}

@keyframes breathe {
  50% {
    opacity: 0.45;
  }
}
</style>
