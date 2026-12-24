<script lang="ts">
export interface TextQuery {
  text: string;
  matchesCase: boolean;
  wholeWord: boolean;
  isPattern: boolean;
}

export const emptyQuery = (): TextQuery => ({ text: "", matchesCase: false, wholeWord: false, isPattern: false });
</script>

<script setup lang="ts">
/** How the text of a search is meant. Sits at the end of its field. */
const query = defineModel<TextQuery>({ required: true });

const OPTIONS = [
  { name: "matchesCase", sign: "Aa", label: "Match case" },
  { name: "wholeWord", sign: "ab", label: "Whole word" },
  { name: "isPattern", sign: ".*", label: "Regular expression" },
] as const;
</script>

<template>
  <span class="options">
    <button
      v-for="{ name, sign, label } in OPTIONS"
      :key="name"
      type="button"
      class="option"
      :class="name"
      :aria-label="label"
      :title="label"
      :aria-pressed="query[name]"
      @mousedown.prevent
      @click="query = { ...query, [name]: !query[name] }"
    >
      {{ sign }}
    </button>
  </span>
</template>

<style scoped>
.options {
  display: flex;
  flex: none;
  gap: 1px;
}

.option {
  min-width: 22px;
  height: 22px;
  padding: 0 3px;
  border: 0;
  border-radius: var(--radius-small);
  background: none;
  color: var(--text-tertiary);
  font: 11px var(--font-mono);
}

/* The signs say what they do. */
.wholeWord {
  text-decoration: underline;
  text-underline-offset: 3px;
}

.option:is(:hover, :focus-visible) {
  outline: none;
  background: var(--bg-hover);
  color: var(--text-primary);
}

.option[aria-pressed="true"] {
  background: var(--bg-selected);
  color: var(--accent-text);
}
</style>
