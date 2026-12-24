<script setup lang="ts">
import { Hierarchy } from "reicon-vue";
import IconButton from "../../ui/IconButton.vue";
import AttachmentList from "./AttachmentList.vue";
import { mentionText, type UserMessage } from "./conversation";
import QuotedReply from "./QuotedReply.vue";

const { message } = defineProps<{ message: UserMessage; canBranch?: boolean }>();
const emit = defineEmits<{ branch: [] }>();
</script>

<template>
  <article class="user" aria-label="You">
    <QuotedReply v-if="message.replyTo" class="reply" :reply="message.replyTo" />
    <AttachmentList v-if="message.attachments.length > 0" :attachments="message.attachments" />
    <p v-if="message.command || message.content.length > 0" class="text">
      <span v-if="message.command" class="chip">/{{ message.command }}</span
      >{{ message.command ? " " : ""
      }}<template v-for="(piece, i) in message.content" :key="i"
        ><template v-if="typeof piece === 'string'">{{ piece }}</template
        ><span v-else class="chip" :title="piece.id">{{ mentionText(piece) }}</span></template
      >
    </p>
    <div v-if="canBranch" class="actions">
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

.chip {
  color: var(--accent-text);
  font-weight: 500;
}
</style>
