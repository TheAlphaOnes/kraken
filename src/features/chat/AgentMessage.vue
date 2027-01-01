<script setup lang="ts">
import { computed, useTemplateRef } from "vue";
import { Hierarchy, Layers, Reply } from "reicon-vue";
import { tokenCount } from "../../lib/token-count";
import Button from "../../ui/Button.vue";
import IconButton from "../../ui/IconButton.vue";
import { useAgentsStore } from "./agents/agents-store";
import AnswerNote from "./AnswerNote.vue";
import ApprovalCard from "./ApprovalCard.vue";
import {
  replyText,
  toBlocks,
  type AgentMessage,
  type Approval,
  type Choice,
  type SummarizedPart,
} from "./conversation";
import StepRow from "./StepRow.vue";
import CopyButton from "../../ui/CopyButton.vue";
import MarkdownText from "../../ui/markdown/MarkdownText.vue";
import FilesChanged from "./FilesChanged.vue";
import PlanList from "./PlanList.vue";
import QuestionCard from "./QuestionCard.vue";
import SubagentsBlock from "./SubagentsBlock.vue";
import WorkBlock from "./WorkBlock.vue";
import WorkStatus from "./WorkStatus.vue";
import { clockTime, formatDuration } from "../../lib/age";

const { message, isLast, goesOnAt } = defineProps<{
  message: AgentMessage;
  isLast: boolean;
  /** It answers a message, which can be asked again. */
  canRetry: boolean;
  /** When the agent goes on by itself after a limit, in milliseconds. */
  goesOnAt?: number;
}>();
const emit = defineEmits<{
  retry: [];
  goOn: [];
  /** What the user did not answer. */
  askAgain: [];
  /** It must not go on by itself. */
  stay: [];
  stop: [];
  answer: [approval: Approval, choice: Choice];
  openSubagent: [id: string];
  stopSubagent: [id: string];
  /** The words to answer. */
  reply: [text: string];
  branch: [];
}>();

const agents = useAgentsStore();
const isWorking = computed(() => message.status === "working");

function summaryLabel({ problem, tokens }: SummarizedPart): string {
  if (problem) return `${message.agent} could not summarize its memory: ${problem}`;
  const room = tokens ? `: ${tokenCount(tokens[0])} to ${tokenCount(tokens[1])} tokens` : " to make room";
  return `${message.agent} summarized its memory${room}`;
}
const canGoOn = computed(() => isLast && (message.status === "failed" || message.status === "interrupted"));
/** "Continue" asks again too. */
const canAskAgain = computed(
  () =>
    isLast &&
    !isWorking.value &&
    !canGoOn.value &&
    message.parts.some((part) => part.type === "answer" && part.result === "missed"),
);
/** The message keeps the name of its agent. */
const provider = computed(() => agents.all.find(({ name }) => name === message.agent)?.id ?? "");
const blocks = computed(() => toBlocks(message.parts));

/** When it ended, and how long it took. */
const time = computed(() => {
  const { startedAt, endedAt } = message;
  if (!endedAt) return "";
  const took = startedAt ? `, took ${formatDuration(Math.round((endedAt - startedAt) / 1000))}` : "";
  return `${clockTime(endedAt)}${took}`;
});

/** Such as "at 6:00 PM" or "on Mon, Dec 28, at 6:00 PM". */
function when(time: number): string {
  const date = new Date(time);
  const clock = date.toLocaleTimeString([], { hour: "numeric", minute: "2-digit" });
  if (date.toDateString() === new Date().toDateString()) return `at ${clock}`;
  return `on ${date.toLocaleDateString([], { weekday: "short", month: "short", day: "numeric" })}, at ${clock}`;
}

const text = computed(() => (isWorking.value ? "" : replyText(message)));

const root = useTemplateRef<HTMLElement>("root");

/** Answers the words that are selected in this reply, or all of it. */
function reply() {
  const selection = window.getSelection();
  const isInside = [selection?.anchorNode, selection?.focusNode].every((node) => node && root.value?.contains(node));
  emit("reply", (isInside && selection?.toString().trim()) || text.value);
}
</script>

<template>
  <article ref="root" class="agent" :aria-label="message.agent" :aria-busy="isWorking">
    <template v-for="(block, i) in blocks" :key="i">
      <MarkdownText
        v-if="block.type === 'text'"
        :source="block.text"
        :is-writing="isWorking && i === blocks.length - 1"
      />
      <SubagentsBlock
        v-else-if="block.type === 'subagents'"
        :agents="block.agents"
        :provider="provider"
        @open="emit('openSubagent', $event)"
        @stop="emit('stopSubagent', $event)"
      />
      <WorkBlock
        v-else-if="block.type === 'work'"
        :steps="block.steps"
        :is-running="isWorking && i === blocks.length - 1"
      />
      <AnswerNote v-else-if="block.type === 'answer'" :answer="block" />
      <StepRow v-else-if="block.type === 'summarized'" :icon="Layers" :has-details="false">
        <template #label>{{ summaryLabel(block) }}</template>
      </StepRow>
    </template>

    <template v-for="approval in message.approvals" :key="approval.id">
      <QuestionCard
        v-if="approval.questions"
        :agent="approval.agent ?? message.agent"
        :questions="approval.questions"
        @answer="emit('answer', approval, { answers: $event })"
        @skip="emit('answer', approval, 'deny')"
      />
      <ApprovalCard
        v-else
        :agent="approval.agent ?? message.agent"
        :approval="approval"
        @answer="emit('answer', approval, $event)"
      />
    </template>
    <FilesChanged v-if="isWorking && message.files?.paths.length" :files="message.files" />
    <PlanList v-if="message.plan?.length" :steps="message.plan" :is-working="isWorking" />
    <WorkStatus v-if="isWorking" class="status" :message="message" @stop="emit('stop')" />
    <p v-if="message.status === 'stopped'" class="note">You stopped this reply.</p>
    <p v-else-if="message.status === 'interrupted'" class="note">KrakenCode closed during this reply.</p>
    <p v-else-if="message.status === 'failed'" class="note failure" role="alert">
      {{ message.error }}
    </p>
    <div v-if="canAskAgain" class="next"><Button @click="emit('askAgain')">Ask again</Button></div>
    <div v-if="canGoOn" class="next">
      <Button v-if="message.parts.length > 0" @click="emit('goOn')">{{
        goesOnAt ? "Continue now" : "Continue"
      }}</Button>
      <Button v-else-if="canRetry" @click="emit('retry')">{{ goesOnAt ? "Try now" : "Try again" }}</Button>
      <template v-if="goesOnAt && message.limitedUntil">
        <span class="note">Goes on by itself {{ when(message.limitedUntil) }}</span>
        <Button @click="emit('stay')">Cancel</Button>
      </template>
    </div>

    <FilesChanged v-if="!isWorking && message.files?.paths.length" :files="message.files" />

    <div v-if="text" class="actions" :class="{ last: isLast }">
      <CopyButton :text="text" label="Copy reply" />
      <IconButton small :icon="Hierarchy" label="Branch from here" @click="emit('branch')" />
      <!-- A press would clear the selection. -->
      <IconButton small :icon="Reply" label="Reply" @mousedown.prevent @click="reply" />
      <span v-if="time" class="time">{{ time }}</span>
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

.next {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: var(--space-3);
}

.time {
  margin-left: var(--space-2);
  color: var(--text-tertiary);
  font-size: 12px;
  font-variant-numeric: tabular-nums;
}

/* The icon, not its larger hit area, lines up with the text. */
.actions {
  display: flex;
  align-items: center;
  margin: calc(-1 * var(--space-2)) 0 0 -5px;
  user-select: none;
  -webkit-user-select: none;
  opacity: 0;
  transition: opacity var(--duration-fast) var(--ease-out);
}

.last,
.agent:is(:hover, :focus-within) > .actions {
  opacity: 1;
}
</style>
