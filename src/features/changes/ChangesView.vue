<script setup lang="ts">
import { storeToRefs } from "pinia";
import type { ThemedToken } from "shiki";
import { computed, nextTick, onBeforeUnmount, onMounted, shallowRef, useTemplateRef, watch } from "vue";
import { MessagePlus, Undo } from "reicon-vue";
import Button from "../../ui/Button.vue";
import CheckBox from "../../ui/CheckBox.vue";
import ConfirmDialog from "../../ui/ConfirmDialog.vue";
import { publishOf } from "../git/publish-api";
import { usePublishStore } from "../git/publish-store";
import PullRequestPage from "../git/PullRequestPage.vue";
import { useSyncStore } from "../git/sync-store";
import { gitOf } from "../project/git-api";
import { baseName, parentFolder, useProjectStore } from "../project/project-store";
import { useChangesStore, type Comment } from "./changes-store";
import { colorsOf } from "./colors";
import CommentBox from "./CommentBox.vue";
import CommentNote from "./CommentNote.vue";
import LineCount from "./LineCount.vue";
import { readPatch, type Line } from "./patch";

/** What changed since the last commit, one file at a time. */
const { agent } = defineProps<{ agent?: string }>();
const emit = defineEmits<{ open: [path: string]; send: [comments: Comment[]] }>();

const { folder } = storeToRefs(useProjectStore());
const changes = useChangesStore();
const publish = usePublishStore();
const { isProposing } = storeToRefs(publish);
const { sync } = storeToRefs(useSyncStore());
const { scope, ignoresSpace, files, isReady, error, active, looks, comments } = storeToRefs(changes);

/** More lines than this are drawn only when the user asks. */
const MOST_LINES = 1500;

const scroller = useTemplateRef<HTMLElement>("scroller");
/** As Git wrote it. */
const patch = shallowRef("");
const lines = shallowRef<Line[]>([]);
const colors = shallowRef<Map<Line, ThemedToken[]> | null>(null);
const problem = shallowRef("");
/** The file that `lines` belongs to. */
const shownPath = shallowRef<string | null>(null);
const showsAll = shallowRef(false);
const shown = computed(() => (showsAll.value ? lines.value : lines.value.slice(0, MOST_LINES)));

const keyOf = ({ kind, number, text }: Comment["line"]) => `${kind} ${number} ${text}`;

/** The line that gets a comment, or whose comment is written again. */
const editing = shallowRef<{ line: Comment["line"]; path: string; id?: string } | null>(null);
const isEditing = (line: Line) => editing.value !== null && keyOf(editing.value.line) === keyOf(line);

const byLine = computed(() => {
  const found = new Map<string, Comment[]>();
  for (const comment of comments.value) {
    if (comment.path !== shownPath.value) continue;
    const key = keyOf(comment.line);
    found.set(key, [...(found.get(key) ?? []), comment]);
  }
  return found;
});
/** The line is not there any more, but the words still count. */
const outdated = computed(() => {
  if (scope.value) return [];
  const keys = new Set(lines.value.map(keyOf));
  const paths = new Set(files.value?.map(({ path }) => path));
  return comments.value.filter(({ path, line }) =>
    path === shownPath.value ? !keys.has(keyOf(line)) : !paths.has(path),
  );
});
const nameOf = ({ path, line }: Comment) => `${baseName(path)}, line ${line.number} before it changed`;

let asked = 0;
async function read() {
  const path = active.value?.path ?? null;
  const project = folder.value;
  const turn = ++asked;
  if (!path || !project) {
    lines.value = [];
    shownPath.value = null;
    return;
  }
  try {
    const next = await gitOf(project).patch({ path, from: active.value?.from }, scope.value, ignoresSpace.value);
    if (turn !== asked) return;
    const isOther = path !== shownPath.value;
    patch.value = next;
    lines.value = readPatch(next);
    colors.value = null;
    problem.value = "";
    shownPath.value = path;
    if (isOther) {
      showsAll.value = false;
      current.value = 0;
      scroller.value?.scrollTo({ top: 0 });
    }
    current.value = Math.min(current.value, Math.max(0, shown.value.length - 1));
    const colored = await colorsOf(path, shown.value);
    if (turn === asked) colors.value = colored;
  } catch (reason) {
    if (turn === asked) problem.value = `Could not show the changes: ${String(reason)}`;
  }
}
// The lines stay in place while the user writes about one of them.
watch([() => active.value?.path, looks, editing, showsAll, ignoresSpace], () => editing.value === null && void read(), {
  immediate: true,
});

// Parts of the file

/** A new file is chosen as a whole, and so is one that is gone or has another name. A merge takes all files. */
const hasParts = computed(
  () =>
    !scope.value &&
    !ignoresSpace.value &&
    !active.value?.from &&
    !sync.value?.unfinished &&
    active.value?.kind === "changed" &&
    active.value.path === shownPath.value,
);
const isLeftOut = (line: Line) => hasParts.value && !changes.isPartPicked(shownPath.value!, line.hunk);
const pickHunk = (hunk: number) => changes.pickPart(shownPath.value!, patch.value, hunk);

/** Waits for a yes, with the patch that the user saw. */
const discarding = shallowRef<{ path: string; patch: string; hunks: number[] } | null>(null);
function askToDiscard(hunk: number) {
  if (!publish.work.doing) discarding.value = { path: shownPath.value!, patch: patch.value, hunks: [hunk] };
}
async function discard() {
  const part = discarding.value;
  discarding.value = null;
  if (part) await publish.discardPart(part);
}

// The keyboard

const current = shallowRef(0);

async function focusLine() {
  await nextTick();
  scroller.value?.querySelector<HTMLElement>('[data-line][tabindex="0"]')?.focus();
}

function moveTo(index: number) {
  current.value = Math.max(0, Math.min(shown.value.length - 1, index));
  void focusLine();
}

async function stepFile(by: number) {
  changes.step(by);
  // The lines of the next file come a moment later.
  scroller.value?.focus();
}
watch(shownPath, () => document.activeElement === scroller.value && void focusLine());

function handleKey(event: KeyboardEvent) {
  if (event.isComposing || event.metaKey || event.ctrlKey || event.altKey) return;
  const isOnLine = (event.target as HTMLElement).matches("[data-line]") || event.target === scroller.value;
  if (event.key === "ArrowDown") moveTo(current.value + 1);
  else if (event.key === "ArrowUp") moveTo(current.value - 1);
  else if (event.key === "ArrowRight") void stepFile(1);
  else if (event.key === "ArrowLeft") void stepFile(-1);
  else if (event.key === " " && isOnLine && hasParts.value && shown.value[current.value])
    pickHunk(shown.value[current.value].hunk);
  else if (["Backspace", "Delete"].includes(event.key) && isOnLine && hasParts.value && shown.value[current.value])
    askToDiscard(shown.value[current.value].hunk);
  else if (event.key === "Enter" && isOnLine && shown.value[current.value]) write(current.value);
  else return;
  event.preventDefault();
}

// Comments

function write(index: number) {
  if (!shownPath.value) return;
  current.value = index;
  editing.value = { line: shown.value[index], path: shownPath.value };
}

function saveComment(text: string) {
  if (!editing.value) return;
  const { path, line, id } = editing.value;
  if (text || id) changes.comment(path, line, text, id);
  closeBox();
}

async function closeBox() {
  editing.value = null;
  await nextTick();
  // A click elsewhere already took the focus.
  if (document.activeElement === document.body) void focusLine();
}

const edit = ({ id, path, line }: Comment) => (editing.value = { id, path, line });
const remove = ({ id, path, line }: Comment) => changes.comment(path, line, "", id);
const editedText = computed(() => comments.value.find(({ id }) => id === editing.value?.id)?.text);

onMounted(() => {
  changes.isShown = true;
  scroller.value?.focus({ preventScroll: true });
});
onBeforeUnmount(() => (changes.isShown = false));

const EMPTY = {
  last: "Nothing changed since the last commit.",
  base: "The branch adds nothing to it.",
  commit: "This commit changed no file of the project.",
};

async function startGit() {
  if (!folder.value) return;
  problem.value = "";
  try {
    await publishOf(folder.value).init();
    await changes.look();
  } catch (reason) {
    problem.value = String(reason);
  }
}

const SIGNS = { same: "", added: "+", removed: "−" };
</script>

<template>
  <div class="view">
    <PullRequestPage
      v-if="isProposing && folder"
      :key="folder"
      :folder="folder"
      :agent="agent"
      @close="isProposing = false"
    />
    <section v-show="!isProposing" class="changes" aria-label="Changes">
      <header class="header" data-tauri-drag-region>
        <template v-if="active">
          <span v-if="parentFolder(active.path)" class="folder">{{ parentFolder(active.path) }}/</span>
          <h1 class="name" :title="active.path">{{ baseName(active.path) }}</h1>
          <span v-if="active.from" class="folder was">was {{ active.from }}</span>
          <LineCount :change="active" />
          <button
            type="button"
            class="link space"
            :aria-pressed="ignoresSpace"
            title="Do not show lines where only spaces or tabs changed"
            @click="ignoresSpace = !ignoresSpace"
          >
            Ignore spaces
          </button>
          <button v-if="active.kind !== 'removed'" type="button" class="link" @click="emit('open', active.path)">
            Open in the editor
          </button>
        </template>
      </header>

      <div ref="scroller" class="scroller" tabindex="-1" @keydown="handleKey">
        <p v-if="error || problem" class="note problem" role="alert">{{ error || problem }}</p>

        <div v-if="outdated.length > 0" class="outdated">
          <template v-for="comment in outdated" :key="comment.id">
            <CommentBox v-if="editing?.id === comment.id" :text="comment.text" @save="saveComment" @cancel="closeBox" />
            <CommentNote
              v-else
              :comment="comment"
              :label="nameOf(comment)"
              @edit="edit(comment)"
              @remove="remove(comment)"
            />
          </template>
        </div>

        <template v-for="(line, i) in shown" :key="i">
          <div v-if="line.hunk !== shown[i - 1]?.hunk && (hasParts || i > 0)" class="gap">
            <CheckBox
              v-if="hasParts"
              class="pick"
              :on="!isLeftOut(line)"
              tabindex="-1"
              :aria-label="`Commit part ${line.hunk + 1}, from line ${line.number}`"
              title="A part of the next commit (Space)"
              @toggle="pickHunk(line.hunk)"
            />
            <span v-if="i > 0" aria-hidden="true">⋯</span>
            <button
              v-if="hasParts"
              type="button"
              class="add discard"
              tabindex="-1"
              :aria-label="`Discard part ${line.hunk + 1}`"
              :title="
                publish.work.doing ? `Wait until this is done: ${publish.work.doing}` : 'Discard this part (Delete)'
              "
              :disabled="publish.work.doing !== null"
              @click="askToDiscard(line.hunk)"
            >
              <Undo :size="14" aria-hidden="true" />
            </button>
          </div>
          <div
            class="line"
            :class="[line.kind, { current: i === current, out: isLeftOut(line) }]"
            data-line
            :tabindex="i === current ? 0 : -1"
            @click="current = i"
            @dblclick="write(i)"
          >
            <span class="number">{{ line.number }}</span>
            <span class="sign" :aria-label="line.kind === 'same' ? undefined : line.kind">{{ SIGNS[line.kind] }}</span>
            <code class="code"
              ><template v-if="colors?.get(line)"
                ><span v-for="(token, t) in colors.get(line)" :key="t" :style="{ color: token.color }">{{
                  token.content
                }}</span></template
              ><template v-else>{{ line.text }}</template></code
            >
            <button type="button" class="add" tabindex="-1" aria-label="Comment on this line" @click.stop="write(i)">
              <MessagePlus :size="14" aria-hidden="true" />
            </button>
          </div>
          <template v-for="comment in byLine.get(keyOf(line))" :key="comment.id">
            <CommentBox
              v-if="editing?.id === comment.id"
              class="comment"
              :text="editedText"
              @save="saveComment"
              @cancel="closeBox"
            />
            <CommentNote v-else class="comment" :comment="comment" @edit="edit(comment)" @remove="remove(comment)" />
          </template>
          <CommentBox v-if="isEditing(line) && !editing?.id" class="comment" @save="saveComment" @cancel="closeBox" />
        </template>

        <div v-if="lines.length > shown.length" class="more">
          <Button @click="showsAll = true">Show all {{ lines.length }} lines</Button>
        </div>

        <template v-if="isReady && !error">
          <p v-if="files === null" class="note">
            This project is not in Git, so there is nothing to compare it with.
            <button type="button" class="link start" @click="startGit">Start with Git</button>
          </p>
          <p v-else-if="files.length === 0" class="note">{{ EMPTY[scope?.type ?? "last"] }}</p>
          <p v-else-if="shownPath && lines.length === 0 && !problem" class="note">
            {{
              active?.from
                ? "Only the name changed."
                : ignoresSpace
                  ? "Only spaces changed."
                  : "This file has no lines to show. It is empty, very large or not text."
            }}
          </p>
        </template>
      </div>

      <footer v-if="files?.length || comments.length > 0" class="footer">
        <span class="keys" aria-hidden="true">
          <span v-if="files && files.length > 1"><kbd>←</kbd><kbd>→</kbd> File</span>
          <span><kbd>↑</kbd><kbd>↓</kbd> Line</span>
          <span><kbd>↵</kbd> Comment</span>
          <span v-if="hasParts"><kbd>Space</kbd> Choose the part</span>
        </span>
        <Button v-if="comments.length > 0" variant="primary" @click="emit('send', changes.takeComments())">
          Add {{ comments.length === 1 ? "1 comment" : `${comments.length} comments` }} to the message
        </Button>
      </footer>
    </section>
    <ConfirmDialog
      v-if="discarding"
      title="Discard this part?"
      confirm-label="Discard"
      is-danger
      @confirm="discard"
      @cancel="discarding = null"
    >
      These lines of <strong>{{ baseName(discarding.path) }}</strong> go back to the last commit. The rest of the file
      stays.
    </ConfirmDialog>
  </div>
</template>

<style scoped>
.view {
  height: 100%;
}

.changes {
  display: flex;
  flex-direction: column;
  height: 100%;
  padding-bottom: calc(var(--bottom-bar-clearance) - var(--space-1));
  font-size: var(--text-small);
}

.header {
  display: flex;
  flex: none;
  align-items: center;
  height: var(--header-height);
  padding-inline: var(--space-4);
}

.folder {
  overflow: hidden;
  color: var(--text-tertiary);
  text-overflow: ellipsis;
  white-space: nowrap;
  pointer-events: none;
}

.name {
  flex: none;
  margin: 0 var(--space-3) 0 0;
  font-size: inherit;
  font-weight: 600;
  pointer-events: none;
}

.link {
  flex: none;
  margin-left: auto;
  padding: 0 0 0 var(--space-3);
  border: 0;
  background: none;
  color: var(--text-tertiary);
  font: inherit;
  transition: color var(--duration-fast) var(--ease-out);
}

.link.space + .link {
  margin-left: 0;
}

.link[aria-pressed="true"] {
  color: var(--accent-text);
}

.was {
  margin-right: var(--space-3);
}

.start {
  padding: 0;
  color: var(--accent-text);
}

.link:hover {
  color: var(--text-primary);
}

.scroller {
  flex: 1;
  min-height: 0;
  padding-inline: var(--space-2);
  outline: none;
  overflow-y: auto;
  overscroll-behavior: contain;
}

.line {
  position: relative;
  display: flex;
  outline: none;
  font: 12.5px/20px var(--font-mono);
}

.line.added {
  background: var(--bg-added);
}

.line.removed {
  background: var(--bg-removed);
}

/* Where the keyboard is. */
.line:focus {
  box-shadow: inset 2px 0 var(--focus-ring);
}

.number,
.sign {
  flex: none;
  color: var(--text-tertiary);
  user-select: none;
}

.number {
  width: 48px;
  text-align: right;
}

.sign {
  width: 28px;
  text-align: center;
}

.added .sign {
  color: var(--text-success);
}

.removed .sign {
  color: var(--text-danger);
}

.code {
  flex: 1;
  min-width: 0;
  font: inherit;
  white-space: pre-wrap;
  overflow-wrap: anywhere;
}

.add {
  position: absolute;
  top: 0;
  right: var(--space-1);
  display: grid;
  place-items: center;
  width: 24px;
  height: 20px;
  padding: 0;
  border: 0;
  border-radius: var(--radius-small);
  background: var(--bg-raised);
  color: var(--text-secondary);
  opacity: 0;
}

.line:is(:hover, :focus) > .add {
  opacity: 1;
}

.add:hover {
  color: var(--text-primary);
}

.comment {
  margin: var(--space-1) var(--space-2) var(--space-2) 76px;
}

.outdated {
  display: grid;
  gap: var(--space-1);
  padding: 0 var(--space-2) var(--space-3);
}

.gap {
  position: relative;
  display: flex;
  align-items: center;
  height: 28px;
  padding-left: 32px;
  color: var(--text-tertiary);
  user-select: none;
}

/* On the line of the numbers. */
.gap > .pick {
  margin-right: var(--space-3);
}

.gap > .discard {
  top: 2px;
  height: 24px;
}

.gap:hover > .discard {
  opacity: 1;
}

/* Not in the next commit. */
.line.out > :is(.number, .sign, .code) {
  opacity: 0.45;
}

.more {
  display: flex;
  justify-content: center;
  padding: var(--space-4);
}

.note {
  margin: 0;
  padding: var(--space-2);
  color: var(--text-secondary);
}

.problem {
  color: var(--text-danger);
}

.footer {
  display: flex;
  flex: none;
  align-items: center;
  justify-content: space-between;
  gap: var(--space-4);
  min-height: calc(var(--control-size) + var(--space-3));
  padding: var(--space-2) var(--space-4) 0;
  color: var(--text-tertiary);
  font-size: 12px;
}

.keys {
  display: flex;
  gap: var(--space-4);
}

kbd {
  display: inline-block;
  min-width: 18px;
  margin-right: var(--space-1);
  padding-inline: var(--space-1);
  border-radius: var(--radius-small);
  background: var(--bg-hover);
  color: var(--text-secondary);
  font: 11px/18px var(--font-ui);
  text-align: center;
}
</style>
