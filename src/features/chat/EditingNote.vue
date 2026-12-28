<script setup lang="ts">
import { computed, shallowRef, watch } from "vue";
import { Edit, X } from "reicon-vue";
import CheckBox from "../../ui/CheckBox.vue";
import IconButton from "../../ui/IconButton.vue";
import type { Touched } from "../project/git-api";
import { useChatsStore, type Chat } from "./chats-store";
import { NOTHING, type Undo, type Undoable } from "./undo";

/** On top of the message box, while an earlier message is in it. */
const { chat, from, isReplacing } = defineProps<{ chat: Chat; from: string; isReplacing: boolean }>();
const emit = defineEmits<{ cancel: [] }>();

const chats = useChatsStore();

/** What to make as it was. Empty until the user wants it. */
const wanted = defineModel<Undo>({ required: true });
wanted.value = NOTHING;

/** Null while it looks, and when the replies changed no files. */
const found = shallowRef<Undoable | null>(null);
const isLooking = shallowRef(false);
const problem = shallowRef("");

const place = computed(() => chat.worktree ?? chat.project);
const later = computed(() => chat.messages.slice(chat.messages.findIndex(({ id }) => id === from)));
const replies = computed(() => later.value.filter(({ role }) => role === "agent").length);
const changedFiles = computed(() =>
  later.value.some((message) => message.role === "agent" && message.files?.place === place.value),
);

const stops = computed(() => {
  const tasks = chats.runningTasks(chat).length > 0;
  const subagents = chats.subagentsOf(chat).some(({ status }) => status === "running");
  return [tasks && "background tasks", subagents && "subagents"].filter(Boolean).join(" and ");
});

const count = (files: Touched[], more = "") => `${files.length} ${more}${files.length === 1 ? "file" : "files"}`;
const names = (files: Touched[]) => files.map(({ path }) => path).join("\n");
const isBusy = computed(() => (found.value?.busy.length ?? 0) > 0);
const others = computed(() => {
  const titles = [...new Set([...(found.value?.by ?? []), ...(found.value?.unread ?? [])])];
  return titles.length === 1 ? titles[0] : `${titles.length} other chats`;
});

/** Only the last look counts. */
let looks = 0;
/** What the last one found, also while the next one looks. */
let known: Undoable | null = null;

async function look() {
  const mine = ++looks;
  found.value = null;
  problem.value = "";
  isLooking.value = true;
  try {
    const now = await chats.lookAtUndo(chat.id, from);
    if (mine !== looks) return;
    keepChoice(now);
    found.value = known = now;
  } catch (reason) {
    if (mine === looks) problem.value = `Its file changes cannot be undone. ${reason}`;
  } finally {
    if (mine === looks) isLooking.value = false;
  }
}

/** What the user chose stays, but never grows to files that they were not told are shared. */
function keepChoice(now: Undoable | null) {
  const { files, shared } = wanted.value;
  if (!now) wanted.value = NOTHING;
  else if (files.length + shared.length > 0) {
    const isSame = !!known && names(known.shared) === names(now.shared);
    wanted.value = { files: files.length > 0 ? now.safe : [], shared: shared.length > 0 && isSame ? now.shared : [] };
  }
}

// Another chat that begins or ends to work changes what can be undone.
const busy = computed(() =>
  chats
    .busyIn(place.value, chat.id)
    .map(({ id }) => id)
    .join(),
);
watch([busy, () => chat.isWorking], () => void look(), { immediate: true });
</script>

<template>
  <div class="editing">
    <p class="line">
      <Edit class="icon" :size="14" aria-hidden="true" />
      <span class="text">
        Editing an earlier message.
        {{ replies === 1 ? "The reply after it goes." : `The ${replies} replies after it go.` }}
        <template v-if="stops">Its {{ stops }} stop.</template>
      </span>
      <IconButton small :icon="X" label="Stop editing" @click="emit('cancel')" />
    </p>
    <p v-if="isReplacing && wanted.files.length + wanted.shared.length > 0" class="line" role="status">
      Undoing the file changes…
    </p>
    <p v-else-if="isLooking && changedFiles" class="line" role="status">Looking at what other chats changed…</p>
    <template v-else-if="found">
      <p v-if="isBusy && found.safe.length + found.shared.length > 0" class="line" role="status">
        {{ found.busy[0] }} is working in this folder. Its files can be undone when it is done.
      </p>
      <label
        v-if="found.safe.length > 0 && (!isBusy || wanted.files.length > 0)"
        class="line choice"
        :title="names(found.safe)"
      >
        <CheckBox
          :on="wanted.files.length > 0"
          @toggle="wanted = { ...wanted, files: wanted.files.length > 0 ? [] : found.safe }"
        />
        <span class="text">Also undo what they changed in {{ count(found.safe) }}, with your own edits there</span>
      </label>
      <label
        v-if="found.shared.length > 0 && (!isBusy || wanted.shared.length > 0)"
        class="line choice"
        :title="names(found.shared)"
      >
        <CheckBox
          :on="wanted.shared.length > 0"
          @toggle="wanted = { ...wanted, shared: wanted.shared.length > 0 ? [] : found.shared }"
        />
        <span class="text">
          {{ count(found.shared, found.safe.length > 0 ? "more " : "") }} may also have been changed in {{ others }}.
          Undo {{ found.shared.length === 1 ? "it" : "them" }} too
        </span>
      </label>
      <p v-if="found.shared.length > 0 && found.unread.length > 0" class="line" role="status">
        Could not tell what {{ found.unread.join(", ") }} changed.
      </p>
    </template>
    <p v-if="problem" class="line problem" role="status">{{ problem }}</p>
  </div>
</template>

<style scoped>
.editing {
  margin-bottom: var(--space-1);
  padding-bottom: var(--space-1);
  border-bottom: 1px solid var(--border-default);
  color: var(--text-secondary);
  font-size: var(--text-small);
}

.line {
  display: flex;
  align-items: center;
  gap: var(--space-2);
  min-height: 28px;
  margin: 0;
  padding-left: var(--space-2);
  overflow-wrap: anywhere;
}

.icon {
  flex: none;
  color: var(--text-tertiary);
}

.text {
  flex: 1;
}

.choice:hover {
  color: var(--text-primary);
}

.problem {
  color: var(--text-danger);
}
</style>
