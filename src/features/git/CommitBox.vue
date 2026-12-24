<script setup lang="ts">
import { storeToRefs } from "pinia";
import { computed, useTemplateRef } from "vue";
import { PenSparkle } from "reicon-vue";
import { hasMainModifier, shortcutLabel } from "../../lib/platform";
import Button from "../../ui/Button.vue";
import { useGitStore } from "../project/git-store";
import { usePublishStore } from "./publish-store";

/** The message for the chosen files, at the bottom of their list. */
const { paths, agent } = defineProps<{
  paths: string[];
  /** The id of the agent that can write the message. */
  agent?: string;
}>();

const publish = usePublishStore();
const { work } = storeToRefs(publish);
const { head } = storeToRefs(useGitStore());
const field = useTemplateRef<HTMLTextAreaElement>("field");

/** Why it cannot commit. Empty when it can. */
const reason = computed(() => {
  if (!head.value?.branch) return "No branch is open. Make one above the message box of the chat.";
  if (paths.length === 0) return "Choose the files to commit";
  if (!work.value.message.trim()) return "Write a message first";
  return "";
});

function commit() {
  if (reason.value) field.value?.focus();
  else void publish.commit(paths);
}

async function write() {
  if (!agent) return;
  const text = await publish.writeMessage(agent, paths);
  if (text === null || !field.value) return;
  field.value.focus();
  field.value.select();
  // Unlike a new value, this can be taken back with the keyboard.
  if (!document.execCommand("insertText", false, text)) work.value.message = text;
}

function handleKey(event: KeyboardEvent) {
  if (event.key !== "Enter" || !hasMainModifier(event) || event.isComposing) return;
  event.preventDefault();
  commit();
}
</script>

<template>
  <section class="commit" aria-label="Commit">
    <p v-if="work.problem" class="text problem" role="alert">{{ work.problem }}</p>
    <p v-else-if="work.notice" class="text done" role="status">
      <span class="words">{{ work.notice.text }}</span>
      <button v-if="work.notice.undo" type="button" class="link" @click="publish.undo()">Undo</button>
    </p>
    <template v-if="paths.length > 0 || work.message">
      <textarea
        ref="field"
        v-model="work.message"
        class="message"
        rows="3"
        placeholder="What changed?"
        aria-label="Message of the commit"
        :title="`${shortcutLabel('↵')} commits`"
        @keydown="handleKey"
      />
      <div class="row">
        <button
          v-if="agent"
          type="button"
          class="link write"
          :disabled="work.isWriting || paths.length === 0"
          @click="write"
        >
          <PenSparkle :size="14" aria-hidden="true" />
          <span :class="{ working: work.isWriting }" data-progress>{{
            work.isWriting ? "Writing…" : "Write a message"
          }}</span>
        </button>
        <Button variant="primary" class="main" :disabled="work.doing !== null" :title="reason" @click="commit">
          {{ work.doing ?? "Commit" }}
        </Button>
      </div>
    </template>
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
  border: 1px solid var(--border-default);
  border-radius: var(--radius-medium);
  outline: none;
  background: var(--bg-raised);
  color: var(--text-primary);
  font: inherit;
  line-height: 1.45;
  resize: none;
  field-sizing: content;
  transition: border-color var(--duration-fast) var(--ease-out);
}

.message:focus {
  border-color: var(--border-strong);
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

.main {
  margin-left: auto;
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
