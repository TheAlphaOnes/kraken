<script setup lang="ts">
import { computed, onMounted, shallowRef } from "vue";
import { Edit, X } from "reicon-vue";
import CheckBox from "../../ui/CheckBox.vue";
import IconButton from "../../ui/IconButton.vue";
import { gitOf, type Touched } from "../project/git-api";
import { useChatsStore, type Chat } from "./chats-store";

/** On top of the message box, while an earlier message is in it. */
const { chat, from } = defineProps<{ chat: Chat; from: string }>();
const emit = defineEmits<{ cancel: [] }>();

const chats = useChatsStore();

/** What to make as it was. Empty until the user wants it. */
const wanted = defineModel<Touched[]>({ required: true });

const touched = shallowRef<Touched[]>([]);
const problem = shallowRef("");

const later = computed(() => chat.messages.slice(chat.messages.findIndex(({ id }) => id === from)));
const replies = computed(() => later.value.filter(({ role }) => role === "agent").length);
const count = computed(() => (touched.value.length === 1 ? "1 file" : `${touched.value.length} files`));
const names = computed(() => touched.value.map(({ path }) => path).join("\n"));

onMounted(async () => {
  const place = chat.worktree ?? chat.project;
  const spans = later.value.flatMap((message) =>
    message.role === "agent" && message.files?.place === place ? [message.files] : [],
  );
  if (spans.length === 0) return;
  try {
    touched.value = await gitOf(place).touched(spans.map(({ before, after }) => ({ before, after })));
  } catch (reason) {
    problem.value = `Its file changes cannot be undone. ${reason}`;
  }
});
</script>

<template>
  <div class="editing">
    <p class="line">
      <Edit class="icon" :size="14" aria-hidden="true" />
      <span class="text">
        Editing an earlier message.
        {{ replies === 1 ? "The reply after it goes." : `The ${replies} replies after it go.` }}
        <template v-if="chats.runningTasks(chat).length > 0">Its background tasks stop.</template>
      </span>
      <IconButton small :icon="X" label="Stop editing" @click="emit('cancel')" />
    </p>
    <label v-if="touched.length > 0" class="line choice" :title="names">
      <CheckBox :on="wanted.length > 0" @toggle="wanted = wanted.length > 0 ? [] : touched" />
      Also undo what they changed in {{ count }}, with your own edits there
    </label>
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
