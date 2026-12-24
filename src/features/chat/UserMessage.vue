<script setup lang="ts">
import { computed, shallowRef } from "vue";
import { Hierarchy } from "reicon-vue";
import { clockTime } from "../../lib/age";
import IconButton from "../../ui/IconButton.vue";
import AttachmentList from "./AttachmentList.vue";
import { mentionText, messageText, type UserMessage } from "./conversation";
import QuotedReply from "./QuotedReply.vue";

const { message } = defineProps<{ message: UserMessage; canBranch?: boolean }>();
const emit = defineEmits<{ branch: [] }>();

/** Pasted logs and files would push the replies far apart. */
const LONG_TEXT = 1400;
const MANY_LINES = 16;
const isLong = computed(() => {
  const text = messageText(message);
  return text.length > LONG_TEXT || text.split("\n").length > MANY_LINES;
});
const isWhole = shallowRef(false);
</script>

<template>
  <article class="user" aria-label="You">
    <QuotedReply v-if="message.replyTo" class="reply" :reply="message.replyTo" />
    <AttachmentList v-if="message.attachments.length > 0" :attachments="message.attachments" />
    <p v-if="message.command || message.content.length > 0" :class="['text', { folded: isLong && !isWhole }]">
      <span v-if="message.command" class="chip">/{{ message.command }}</span
      >{{ message.command ? " " : ""
      }}<template v-for="(piece, i) in message.content" :key="i"
        ><template v-if="typeof piece === 'string'">{{ piece }}</template
        ><span v-else class="chip" :title="piece.id">{{ mentionText(piece) }}</span></template
      >
    </p>
    <button v-if="isLong" type="button" class="more" :aria-expanded="isWhole" @click="isWhole = !isWhole">
      {{ isWhole ? "Show less" : "Show all" }}
    </button>
    <div v-if="canBranch" class="actions">
      <span v-if="message.sentAt" class="time">{{ clockTime(message.sentAt) }}</span>
      <IconButton small :icon="Hierarchy" label="Edit in a new branch" @click="emit('branch')" />
    </div>
  </article>
</template>

<style scoped>
.user {
  position: relative;
  display: grid;
  justify-items: end;
  gap: var(--space-2);
}

.reply {
  max-width: 80%;
  padding-inline: var(--space-4);
}

/* In the space below the message, so that nothing moves. */
.actions {
  position: absolute;
  display: flex;
  align-items: center;
  gap: var(--space-1);
  top: 100%;
  right: 0;
  opacity: 0;
  transition: opacity var(--duration-fast) var(--ease-out);
}

.user:is(:hover, :focus-within) > .actions {
  opacity: 1;
}

.text {
  max-width: 80%;
  margin: 0;
  padding: 10px var(--space-4);
  border-radius: 18px;
  background: var(--bg-selected);
  line-height: 1.5;
  white-space: pre-wrap;
  overflow-wrap: anywhere;
}

.folded {
  max-height: 240px;
  overflow: hidden;
  mask-image: linear-gradient(#000 70%, transparent);
}

.more {
  padding: 0 var(--space-2);
  border: 0;
  border-radius: var(--radius-small);
  background: none;
  color: var(--text-secondary);
  font-size: var(--text-small);
}

.more:hover {
  color: var(--text-primary);
}

.time {
  color: var(--text-tertiary);
  font-size: 12px;
  font-variant-numeric: tabular-nums;
}

.chip {
  color: var(--accent-text);
  font-weight: 500;
}
</style>
