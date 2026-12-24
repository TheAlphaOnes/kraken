<script setup lang="ts">
import { computed, nextTick, onMounted, shallowRef, useTemplateRef, watch } from "vue";
import { ArrowLeft, ArrowRight, PenSparkle } from "reicon-vue";
import { hasMainModifier } from "../../lib/platform";
import { useSettingsStore } from "../../lib/settings";
import Button from "../../ui/Button.vue";
import IconButton from "../../ui/IconButton.vue";
import Switch from "../../ui/Switch.vue";
import { useGitStore } from "../project/git-store";
import BasePicker from "./BasePicker.vue";
import { githubOf, type NewPullRequest } from "./github-api";
import { usePublishStore } from "./publish-store";
import { useSyncStore } from "./sync-store";

/** A new pull request, written like a document. It begins with the commits and the template. */
const { folder, agent } = defineProps<{
  folder: string;
  /** The id of the agent that can write it. */
  agent?: string;
}>();
const emit = defineEmits<{ close: [] }>();

const git = useGitStore();
const sync = useSyncStore();
const settings = useSettingsStore();
const publish = usePublishStore();
const branch = computed(() => git.head?.branch ?? "");

/** Kept in the store, so that a look at the files does not lose it. */
const wanted = computed(() => publish.work.pullRequest);
const isWriting = shallowRef(false);
const problem = shallowRef("");
const isPushing = computed(() => !sync.sync?.isPublished || sync.sync.ahead > 0);
const doing = computed(() => publish.work.doing);
const canMake = computed(() => !doing.value && !isWriting.value && !!wanted.value?.title.trim() && !!wanted.value.base);

const title = useTemplateRef<HTMLTextAreaElement>("title");
const body = useTemplateRef<HTMLTextAreaElement>("body");

/** What the commits say. The user has not written anything while it is the same. */
let begun: Pick<NewPullRequest, "title" | "body"> | null = null;

async function begin(base?: string) {
  const mine = publish.work;
  problem.value = "";
  try {
    const draft = await githubOf(folder).draft(base);
    const now = mine.pullRequest;
    const isOwn = now && (now.title !== (begun?.title ?? "") || now.body !== (begun?.body ?? ""));
    begun = { title: draft.title, body: draft.body };
    if (!isOwn) mine.pullRequest = { isDraft: now?.isDraft ?? false, ...draft };
  } catch (reason) {
    problem.value = publish.textOf(reason);
    mine.pullRequest ??= { title: "", body: "", base: base ?? "", isDraft: false };
  }
}

onMounted(async () => {
  if (!wanted.value) await begin();
  await nextTick();
  title.value?.focus();
});

function changeBase(base: string) {
  if (!wanted.value || base === wanted.value.base) return;
  wanted.value.base = base;
  void begin(base);
}

async function write() {
  const mine = publish.work.pullRequest;
  if (!agent || !mine?.base || isWriting.value) return;
  isWriting.value = true;
  problem.value = "";
  try {
    const text = await githubOf(folder).write(agent, mine.base, settings.creditsKraken);
    // Unlike new values, these can be taken back with the keyboard.
    replace(body.value, text.body) || (mine.body = text.body);
    replace(title.value, text.title) || (mine.title = text.title);
  } catch (reason) {
    problem.value = `Could not write the text. ${publish.textOf(reason)}`;
  } finally {
    isWriting.value = false;
  }
}

function replace(field: HTMLTextAreaElement | null, text: string): boolean {
  if (!field) return false;
  field.focus();
  field.select();
  return document.execCommand("insertText", false, text);
}

async function create() {
  if (!canMake.value || !wanted.value) return;
  problem.value = "";
  if (await publish.createPullRequest({ ...wanted.value, title: wanted.value.title.trim() })) emit("close");
  else problem.value = publish.work.problem;
}

function handleKey(event: KeyboardEvent) {
  if (event.isComposing) return;
  if (event.key === "Escape") emit("close");
  else if (event.key === "Enter" && hasMainModifier(event)) void create();
  // A title is one line, also when it is long enough to wrap.
  else if (event.key === "Enter" && event.target === title.value) body.value?.focus();
  else return;
  event.preventDefault();
}

// It belongs to one branch.
watch(branch, () => {
  publish.work.pullRequest = null;
  emit("close");
});
</script>

<template>
  <section class="page" aria-label="New pull request" @keydown="handleKey">
    <header class="header" data-tauri-drag-region>
      <IconButton small class="back" :icon="ArrowLeft" label="Back to the changes" @click="emit('close')" />
      <span class="branch" :title="branch">{{ branch }}</span>
      <ArrowRight class="arrow" :size="14" aria-label="into" />
      <BasePicker
        v-if="wanted"
        :folder="folder"
        :branch="branch"
        :model-value="wanted.base"
        @update:model-value="changeBase"
      />
    </header>

    <div class="scroller">
      <div v-if="wanted" class="paper" :class="{ writing: isWriting }">
        <textarea
          ref="title"
          v-model="wanted.title"
          class="title"
          rows="1"
          placeholder="Title"
          aria-label="Title"
          :readonly="isWriting"
        />
        <textarea
          ref="body"
          v-model="wanted.body"
          class="body"
          placeholder="What changes, and why?"
          aria-label="Description"
          :readonly="isWriting"
        />
      </div>
    </div>

    <p v-if="problem" class="problem" role="alert">{{ problem }}</p>
    <footer class="footer">
      <button v-if="agent" type="button" class="write" :disabled="isWriting || !wanted?.base" @click="write">
        <PenSparkle :size="14" aria-hidden="true" />
        <span :class="{ working: isWriting }" data-progress>{{ isWriting ? "Writing…" : "Write it for me" }}</span>
      </button>
      <label v-if="wanted" class="draft">
        <Switch v-model="wanted.isDraft" aria-label="Draft" />
        Draft
      </label>
      <Button class="create" variant="primary" :disabled="!canMake" @click="create">
        {{ doing ?? (isPushing ? "Push and create" : "Create pull request") }}
      </Button>
    </footer>
  </section>
</template>

<style scoped>
.page {
  display: flex;
  flex-direction: column;
  height: 100%;
  padding-bottom: calc(var(--bottom-bar-clearance) - var(--space-1));
  font-size: var(--text-small);
}

.header,
.footer {
  display: flex;
  flex: none;
  align-items: center;
  padding-inline: var(--space-4);
}

.header {
  gap: 6px;
  height: var(--header-height);
}

.back {
  margin-left: -7px;
}

.branch {
  min-width: 0;
  overflow: hidden;
  color: var(--text-secondary);
  text-overflow: ellipsis;
  white-space: nowrap;
  pointer-events: none;
}

.arrow {
  flex: none;
  margin-left: 2px;
  color: var(--text-tertiary);
}

.scroller {
  flex: 1;
  min-height: 0;
  overflow-y: auto;
  overscroll-behavior: contain;
}

.paper {
  display: flex;
  flex-direction: column;
  gap: var(--space-4);
  max-width: 680px;
  min-height: 100%;
  margin-inline: auto;
  padding: var(--space-6);
  transition: opacity var(--duration-fast) var(--ease-out);
}

.writing {
  opacity: 0.5;
}

/* The caret shows where the focus is. */
.title,
.body {
  width: 100%;
  padding: 0;
  border: 0;
  outline: none;
  background: none;
  color: var(--text-primary);
  font: inherit;
  resize: none;
  field-sizing: content;
}

.title {
  flex: none;
  font-size: var(--text-title);
  font-weight: 600;
  letter-spacing: -0.02em;
  line-height: 1.25;
}

.body {
  flex: 1;
  color: var(--text-secondary);
  font-size: 14px;
  line-height: 1.6;
}

.title::placeholder,
.body::placeholder {
  color: var(--text-tertiary);
}

.footer {
  gap: var(--space-4);
  min-height: calc(var(--control-size) + var(--space-3));
  padding-top: var(--space-2);
}

.write,
.draft {
  display: flex;
  align-items: center;
  color: var(--text-secondary);
}

.write {
  gap: 6px;
  height: 28px;
  padding: 0;
  border: 0;
  background: none;
  font: inherit;
  transition: color var(--duration-fast) var(--ease-out);
}

.write:hover {
  color: var(--text-primary);
}

.write:disabled {
  color: var(--text-tertiary);
  pointer-events: none;
}

.draft {
  gap: var(--space-2);
}

.create {
  margin-left: auto;
}

.problem {
  flex: none;
  max-height: 120px;
  margin: 0;
  padding: var(--space-2) var(--space-4);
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
