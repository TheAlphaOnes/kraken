<script setup lang="ts">
import { computed, shallowRef } from "vue";
import Button from "../../ui/Button.vue";
import type { Starts } from "../project/api";
import { useProjectStore } from "../project/project-store";

/** Stands in the place of the message box until the user trusts the folder. */
const { starts, name } = defineProps<{ starts: Starts[]; name: string }>();
const emit = defineEmits<{ trusted: [] }>();

const { trust } = useProjectStore();
const problem = shallowRef("");
const isSaving = shallowRef(false);

const byFile = computed(() => {
  const files = new Map<string, string[]>();
  for (const { file, what } of starts) files.set(file, [...(files.get(file) ?? []), what]);
  return [...files];
});

async function accept() {
  isSaving.value = true;
  problem.value = "";
  try {
    await trust();
    emit("trusted");
  } catch (reason) {
    problem.value = String(reason);
  } finally {
    isSaving.value = false;
  }
}
</script>

<template>
  <section class="card" aria-labelledby="trust-title">
    <h2 id="trust-title" class="title">Do you trust “{{ name }}”?</h2>
    <p class="about">
      Agents read what is in this folder and can run it. Go on only if you know where its files come from.
    </p>
    <template v-if="starts.length > 0">
      <p class="about">These start together with an agent:</p>
      <dl class="starts" tabindex="0" aria-label="What starts with an agent">
        <template v-for="[file, asked] in byFile" :key="file">
          <dt>{{ file }}</dt>
          <dd v-for="(what, i) in asked" :key="i">{{ what }}</dd>
        </template>
      </dl>
    </template>
    <p v-if="problem" class="problem" role="alert">{{ problem }}</p>
    <div class="buttons">
      <span class="note">You can look at the files first. Nothing starts until you say so.</span>
      <Button variant="primary" :disabled="isSaving" @click="accept">Trust this folder</Button>
    </div>
  </section>
</template>

<style scoped>
.card {
  display: grid;
  gap: var(--space-3);
  padding: var(--space-4);
  border-radius: 16px;
  background: var(--bg-root);
  box-shadow: var(--shadow-panel);
  font-size: var(--text-small);
}

.card > * {
  min-width: 0;
  margin: 0;
}

.title {
  font-size: var(--text-body);
  font-weight: 600;
}

.about {
  color: var(--text-secondary);
  line-height: 1.5;
}

.starts {
  max-height: 180px;
  overflow-y: auto;
  padding: var(--space-2) var(--space-3);
  border-radius: var(--radius-medium);
  background: var(--bg-hover);
  font: 12px/20px var(--font-mono);
}

.starts:focus-visible {
  outline: 2px solid var(--focus-ring);
}

.starts dt {
  color: var(--text-tertiary);
}

.starts dd + dt {
  margin-top: var(--space-2);
}

.starts dd {
  margin: 0;
  overflow-wrap: anywhere;
}

.buttons {
  display: flex;
  align-items: center;
  gap: var(--space-3);
}

.note {
  flex: 1;
  color: var(--text-tertiary);
  font-size: 12px;
}

.problem {
  color: var(--text-danger);
}
</style>
