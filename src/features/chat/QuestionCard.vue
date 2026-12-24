<script setup lang="ts">
import { computed, nextTick, onMounted, reactive, shallowRef, useTemplateRef } from "vue";
import { Check } from "reicon-vue";
import Button from "../../ui/Button.vue";
import type { Answers, Asked } from "./conversation";

/** What an agent wants to know, one question at a time. It waits for the answers. */
const { agent, questions } = defineProps<{ agent: string; questions: readonly Asked[] }>();
const emit = defineEmits<{ answer: [answers: Answers]; skip: [] }>();

const index = shallowRef(0);
const question = computed(() => questions[index.value]);
const isLast = computed(() => index.value === questions.length - 1);

/** The chosen options and the own words, by the id of the question. */
const chosen = reactive<Record<string, string[]>>({});
const written = reactive<Record<string, string>>({});

const picked = computed(() => chosen[question.value.id] ?? []);
const answer = computed(() => {
  const own = (written[question.value.id] ?? "").trim();
  return own ? [...picked.value, own] : picked.value;
});

const list = useTemplateRef<HTMLElement>("list");
const rows = () => [...(list.value?.querySelectorAll<HTMLElement>("button, input") ?? [])];

async function show(next: number) {
  index.value = next;
  await nextTick();
  rows()[0]?.focus();
}

function pick(name: string) {
  const { id, takesMany } = question.value;
  if (takesMany) {
    chosen[id] = picked.value.includes(name) ? picked.value.filter((other) => other !== name) : [...picked.value, name];
    return;
  }
  chosen[id] = [name];
  written[id] = "";
  goOn();
}

function write(event: Event) {
  const { id, takesMany } = question.value;
  written[id] = (event.target as HTMLInputElement).value;
  if (!takesMany && written[id]) chosen[id] = [];
}

function goOn() {
  if (answer.value.length === 0) return;
  if (!isLast.value) return void show(index.value + 1);
  emit(
    "answer",
    Object.fromEntries(
      questions.map(({ id }) => [id, [...(chosen[id] ?? []), (written[id] ?? "").trim()].filter(Boolean)]),
    ),
  );
}

function handleKey(event: KeyboardEvent) {
  if (event.isComposing) return;
  const all = rows();
  const isWriting = event.target instanceof HTMLInputElement;
  const step = event.key === "ArrowDown" ? 1 : event.key === "ArrowUp" ? -1 : 0;
  const option = isWriting ? undefined : question.value.options[Number(event.key) - 1];
  if (step !== 0) all[(all.indexOf(event.target as HTMLElement) + step + all.length) % all.length]?.focus();
  else if (option) pick(option.name);
  else if (event.key === "Enter" && isWriting) goOn();
  else return;
  event.preventDefault();
}

onMounted(() => {
  // Not while the user writes the next message.
  const field = document.activeElement;
  const isWriting =
    field instanceof HTMLInputElement ? field.value : field?.matches("[contenteditable]") && field.textContent;
  if (!isWriting) rows()[0]?.focus({ preventScroll: true });
});
</script>

<template>
  <section class="card" role="group" :aria-label="`${agent} asks`">
    <p class="title" role="status">
      {{ agent }} asks<span v-if="questions.length > 1" class="count">{{ index + 1 }} of {{ questions.length }}</span>
    </p>
    <p class="question">{{ question.text }}</p>

    <div
      ref="list"
      class="answers"
      :role="question.takesMany ? 'group' : 'radiogroup'"
      :aria-label="question.text"
      @keydown="handleKey"
    >
      <button
        v-for="({ name, description }, i) in question.options"
        :key="name"
        type="button"
        class="row"
        :role="question.takesMany ? 'checkbox' : 'radio'"
        :aria-checked="picked.includes(name)"
        @click="pick(name)"
      >
        <span class="mark" aria-hidden="true">
          <Check v-if="picked.includes(name)" :size="14" />
          <template v-else>{{ i + 1 }}</template>
        </span>
        <span class="words">
          <span class="name">{{ name }}</span>
          <span v-if="description" class="description">{{ description }}</span>
        </span>
      </button>
      <input
        :key="question.id"
        class="row own"
        type="text"
        :value="written[question.id] ?? ''"
        :placeholder="question.options.length > 0 ? 'Something else' : 'Your answer'"
        aria-label="Answer in your own words"
        autocomplete="off"
        @input="write"
      />
    </div>

    <div class="buttons">
      <Button class="skip" @click="emit('skip')">Skip</Button>
      <Button v-if="index > 0" @click="show(index - 1)">Back</Button>
      <Button variant="primary" :disabled="answer.length === 0" @click="goOn">{{ isLast ? "Answer" : "Next" }}</Button>
    </div>
  </section>
</template>

<style scoped>
.card {
  display: grid;
  gap: var(--space-3);
  padding: var(--space-4);
  border-radius: var(--radius-large);
  background: var(--bg-root);
  font-size: var(--text-small);
}

.card > * {
  min-width: 0;
}

.title,
.question {
  margin: 0;
}

.title {
  color: var(--text-secondary);
}

.count {
  margin-left: var(--space-2);
  color: var(--text-tertiary);
  font-variant-numeric: tabular-nums;
}

.question {
  font-size: var(--text-body);
  font-weight: 600;
  line-height: 1.5;
  overflow-wrap: anywhere;
}

.answers {
  display: grid;
  gap: 1px;
}

.row {
  display: flex;
  gap: var(--space-2);
  min-width: 0;
  min-height: 36px;
  padding: var(--space-2);
  border: 0;
  border-radius: var(--radius-medium);
  outline: none;
  background: none;
  color: var(--text-primary);
  font: inherit;
  line-height: 20px;
  text-align: left;
}

.row:hover {
  background: var(--bg-hover);
}

/* The same highlight as in every list of the app. */
.row:focus {
  background: var(--bg-selected);
}

.mark {
  display: grid;
  flex: none;
  place-items: center;
  width: 20px;
  height: 20px;
  color: var(--text-tertiary);
  font-variant-numeric: tabular-nums;
}

.row[aria-checked="true"] .mark {
  color: var(--accent-text);
}

.words {
  display: grid;
  min-width: 0;
  overflow-wrap: anywhere;
}

.name {
  font-weight: 500;
}

.description {
  color: var(--text-secondary);
}

.answers {
  margin-inline: calc(-1 * var(--space-2));
}

/* Its words start where those of the options do. */
.own {
  padding-left: 36px;
}

.own::placeholder {
  color: var(--text-tertiary);
}

.buttons {
  display: flex;
  gap: var(--space-2);
}

.skip {
  margin-right: auto;
}
</style>
