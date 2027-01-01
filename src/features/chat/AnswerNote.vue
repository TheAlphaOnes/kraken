<script setup lang="ts">
import { CheckCircle, CloseCircle, HelpCircle } from "reicon-vue";
import { answerLabel, type AnswerPart } from "./conversation";
import StepRow from "./StepRow.vue";

/** What the user answered, or that they did not. */
const { answer } = defineProps<{ answer: AnswerPart }>();

const ICONS = {
  always: CheckCircle,
  answered: CheckCircle,
  denied: CloseCircle,
  skipped: CloseCircle,
  missed: HelpCircle,
};
</script>

<template>
  <StepRow :icon="ICONS[answer.result]" :has-details="false">
    <template #label>
      <span :title="answer.words ? `${answer.target}\n${answer.words}` : answer.target">
        <template v-if="answer.agent">{{ answer.agent }}: </template>{{ answerLabel(answer) }} {{ answer.target }}
        <span v-if="answer.words" class="words">{{ answer.words }}</span>
      </span>
    </template>
  </StepRow>
</template>

<style scoped>
.words {
  margin-left: var(--space-1);
  color: var(--text-primary);
}
</style>
