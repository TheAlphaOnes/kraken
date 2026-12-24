<script setup lang="ts">
import { computed } from "vue";
import Button from "../../ui/Button.vue";
import { useAgentsStore } from "./agents/agents-store";
import ApprovalCard from "./ApprovalCard.vue";
import { replyText, toBlocks, type AgentMessage, type Approval, type Choice } from "./conversation";
import CopyButton from "./CopyButton.vue";
import MarkdownText from "./markdown/MarkdownText.vue";
import SubagentsBlock from "./SubagentsBlock.vue";
import WorkBlock from "./WorkBlock.vue";
import WorkStatus from "./WorkStatus.vue";

const { message, isLast } = defineProps<{
  message: AgentMessage;
  isLast: boolean;
}>();
const emit = defineEmits<{
  retry: [];
  stop: [];
  answer: [approval: Approval, choice: Choice];
  openSubagent: [id: string];
}>();

const agents = useAgentsStore();
const isWorking = computed(() => message.status === "working");
/** The message keeps the name of its agent. */
const provider = computed(() => agents.all.find(({ name }) => name === message.agent)?.id ?? "");
const blocks = computed(() => toBlocks(message.parts));

const text = computed(() => (isWorking.value ? "" : replyText(message)));
</script>

<template>
  <article class="agent" :aria-label="message.agent" :aria-busy="isWorking">
    <template v-for="(block, i) in blocks" :key="i">
      <MarkdownText v-if="block.type === 'text'" :source="block.text" />
      <SubagentsBlock
        v-else-if="block.type === 'subagents'"
        :agents="block.agents"
        :provider="provider"
        @open="emit('openSubagent', $event)"
      />
      <WorkBlock v-else :steps="block.steps" :is-running="isWorking && i === blocks.length - 1" />
    </template>

    <ApprovalCard
      v-for="approval in message.approvals"
      :key="approval.id"
      :agent="message.agent"
      :approval="approval"
      @answer="emit('answer', approval, $event)"
    />
    <WorkStatus v-if="isWorking" class="status" :message="message" @stop="emit('stop')" />
    <p v-if="message.status === 'stopped'" class="note">You stopped this reply.</p>
    <p v-else-if="message.status === 'failed'" class="note failure" role="alert">
      {{ message.error }}
    </p>
    <Button v-if="message.status === 'failed' && isLast" class="retry" @click="emit('retry')">Try again</Button>

    <div v-if="text" class="actions" :class="{ last: isLast }">
      <CopyButton :text="text" label="Copy reply" />
    </div>
  </article>
</template>

<style scoped>
.agent {
  display: grid;
  gap: var(--space-4);
  min-width: 0;
}

.agent > * {
  min-width: 0;
}

.status {
  margin-top: var(--space-3);
}

.note {
  margin: 0;
  color: var(--text-secondary);
}

.failure {
  color: var(--text-danger);
}

.retry {
  justify-self: start;
}

/* The icon, not its larger hit area, lines up with the text. */
.actions {
  display: flex;
  margin: calc(-1 * var(--space-2)) 0 0 -5px;
  opacity: 0;
  transition: opacity var(--duration-fast) var(--ease-out);
}

.last,
.agent:is(:hover, :focus-within) > .actions {
  opacity: 1;
}
</style>
