<script setup lang="ts">
import { computed, onMounted, useTemplateRef } from "vue";
import { ArrowLeft } from "reicon-vue";
import { hasMainModifier } from "../../../lib/platform";
import Button from "../../../ui/Button.vue";
import IconButton from "../../../ui/IconButton.vue";
import type { ProjectSkill } from "./skills-api";
import { useSkillsStore } from "./skills-store";

/** A skill of the user, written like a document. */
const emit = defineEmits<{ close: []; made: [skill: ProjectSkill | null] }>();

const skills = useSkillsStore();
const { draft } = skills;
const name = useTemplateRef<HTMLInputElement>("name");
const canMake = computed(
  () => !skills.busy && [draft.name, draft.description, draft.text].every((text) => text.trim() !== ""),
);

async function make() {
  if (!canMake.value) return;
  const made = await skills.make();
  if (!skills.problem) emit("made", made);
}

function handleKey(event: KeyboardEvent) {
  if (event.isComposing) return;
  if (event.key === "Escape") emit("close");
  else if (event.key === "Enter" && hasMainModifier(event)) void make();
  else return;
  event.preventDefault();
}

onMounted(() => name.value?.focus());
</script>

<template>
  <section class="page" aria-label="Write a skill" @keydown="handleKey">
    <IconButton small class="back" :icon="ArrowLeft" label="Back to the skills" @click="emit('close')" />
    <input
      ref="name"
      v-model="draft.name"
      class="name"
      type="text"
      maxlength="64"
      placeholder="Name"
      aria-label="Name"
      autocomplete="off"
      spellcheck="false"
    />
    <textarea
      v-model="draft.description"
      class="description"
      rows="1"
      placeholder="What is it for, and when should an agent use it?"
      aria-label="What it is for"
    />
    <textarea
      v-model="draft.text"
      class="text"
      placeholder="What should the agent do? Write it as you would explain it to a colleague."
      aria-label="Instructions"
    />
    <p v-if="skills.problem" class="problem" role="alert">{{ skills.problem }}</p>
    <footer class="footer">
      <span class="hint">Saved in .kraken/skills of this project. Every agent can use it with $ in the chat.</span>
      <Button variant="primary" :disabled="!canMake" @click="make">Save skill</Button>
    </footer>
  </section>
</template>

<style scoped>
.page {
  display: flex;
  flex-direction: column;
  gap: var(--space-4);
  max-width: calc(var(--composer-width) + 2 * var(--space-3));
  height: 100%;
  margin-inline: auto;
  padding: var(--space-4) var(--space-6) calc(var(--bottom-bar-clearance) - var(--space-1));
  font-size: var(--text-small);
}

.back {
  flex: none;
  margin-left: -7px;
}

/* The caret shows where the focus is. */
.name,
.description,
.text {
  width: 100%;
  padding: 0;
  border: 0;
  outline: none;
  background: none;
  color: var(--text-primary);
  font: inherit;
  resize: none;
}

.name {
  flex: none;
  font-size: var(--text-title);
  font-weight: 600;
  letter-spacing: -0.02em;
}

.description {
  flex: none;
  max-height: 120px;
  field-sizing: content;
  font-size: var(--text-body);
  line-height: 1.5;
}

.text {
  flex: 1;
  min-height: 0;
  color: var(--text-secondary);
  font-size: 14px;
  line-height: 1.6;
}

:is(.name, .description, .text)::placeholder {
  color: var(--text-tertiary);
}

.problem {
  margin: 0;
  color: var(--text-danger);
}

.footer {
  display: flex;
  flex: none;
  align-items: center;
  gap: var(--space-4);
}

.hint {
  flex: 1;
  color: var(--text-tertiary);
  font-size: 12px;
}
</style>
