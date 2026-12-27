<script setup lang="ts">
import { computed, onMounted, shallowRef, useTemplateRef } from "vue";
import { ArrowLeft, Check, Github, MinusCircle, X } from "reicon-vue";
import { shortAge } from "../../lib/age";
import { hasMainModifier } from "../../lib/platform";
import Button from "../../ui/Button.vue";
import IconButton from "../../ui/IconButton.vue";
import MarkdownText from "../../ui/markdown/MarkdownText.vue";
import type { PageActions } from "../../ui/markdown/render";
import { githubOf, type ItemDetails } from "../git/github-api";
import { useGithubStore } from "../git/github-store";
import { problemText, type Work } from "./begin-chat";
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
  const { state, author, labels } = shown.value;
  const review = state === "open" && pull.value?.review;
  return [
    STATES[state],
    author && `by ${author}`,
    pull.value && `${details.value?.branch} into ${pull.value.base}`,
    review && REVIEWS[review],
    state === "open" && pull.value?.hasConflicts && "Has conflicts",
    ...labels,
  ].filter((fact): fact is string => Boolean(fact));
});

/** The next thing that an agent can do with it. */
const next = computed((): { work: Work; label: string } | null => {
  if (item.kind === "issue") return { work: "issue", label: "Work on it" };
  const { state } = shown.value;
  if (!pull.value || state === "merged" || state === "closed") return null;
  if (item.why === "review") return { work: "review", label: "Review it" };
  if (checks.value[0]?.state === "failed") return { work: "failed", label: "Fix the checks" };
  if (pull.value.hasConflicts) return { work: "conflicts", label: "Resolve the conflicts" };
  if (pull.value.review === "changesRequested") return { work: "changes", label: "Answer the review" };
  return { work: "review", label: "Review it" };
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
          Open in a chat
        </Button>
        <Button v-if="next" variant="primary" :disabled="isOpening" @click="emit('begin', next.work)">
          {{ isOpening ? "Opening…" : next.label }}
        </Button>
      </header>
      <p v-if="problem" class="problem" role="alert">{{ problem }}</p>

      <div class="head">
        <h2 class="title">{{ shown.title }}</h2>
        <p class="facts">
          <ItemMark :item="shown" />
          <span v-for="fact in facts" :key="fact">{{ fact }}</span>
          <span v-if="pull && details" class="size">
            <span class="added">+{{ details.additions }}</span> <span class="removed">−{{ details.deletions }}</span> in
            {{ details.files === 1 ? "1 file" : `${details.files} files` }}
          </span>
        </p>
      </div>

      <p v-if="loadProblem" class="problem" role="alert">{{ loadProblem }} <Button @click="load">Try again</Button></p>
      <p v-else-if="!details" class="quiet" role="status">Asking GitHub…</p>
      <template v-else>
        <MarkdownText v-if="details.body" class="text" :source="details.body" :page="actions" />
        <p v-else class="quiet">No description.</p>

        <section v-if="checks.length > 0">
          <h3 class="part">Checks</h3>
          <ul class="checks">
            <li v-for="(check, i) in checks" :key="i">
              <button type="button" class="check" :disabled="!check.url" @click="github.openPage(check.url)">
                <component :is="MARKS[check.state]" v-if="MARKS[check.state]" :class="check.state" :size="14" />
                <span v-else class="dot" data-progress />
                <span class="name">{{ check.name }}</span>
                <span class="quiet">{{ check.state }}</span>
              </button>
            </li>
          </ul>
        </section>

        <section>
          <h3 class="part">{{ details.remarks.length > 0 ? "Comments" : "No comments yet" }}</h3>
          <div v-for="(remark, i) in details.remarks" :key="i" class="remark">
            <p class="who">
              <strong>{{ remark.author || "Somebody" }}</strong>
              <span v-if="remark.verdict" :class="remark.verdict">{{ REVIEWS[remark.verdict] }}</span>
              <span class="quiet">{{ ageOf(remark.writtenAt) }}</span>
            </p>
            <MarkdownText v-if="remark.body" class="text" :source="remark.body" :page="actions" />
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
  width: calc(100% + 2 * var(--space-2));
  height: 30px;
  margin-inline: calc(-1 * var(--space-2));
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

.remark {
  display: grid;
  gap: var(--space-2);
  padding-block: var(--space-3);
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
