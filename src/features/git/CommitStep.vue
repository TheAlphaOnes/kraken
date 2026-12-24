<script setup lang="ts">
import { onMounted, useTemplateRef } from "vue";
import { ArrowLeft } from "reicon-vue";
import IconButton from "../../ui/IconButton.vue";

/** A short question in the place of the commit box. */
const { title } = defineProps<{ title: string }>();
const emit = defineEmits<{ back: [] }>();

const root = useTemplateRef<HTMLElement>("root");
onMounted(() => root.value?.querySelector("input")?.select());
</script>

<template>
  <section ref="root" class="step" :aria-label="title" @keydown.esc.stop.prevent="emit('back')">
    <header class="header">
      <IconButton small class="back" :icon="ArrowLeft" label="Back" shortcut="Esc" @click="emit('back')" />
      <h3 class="title">{{ title }}</h3>
    </header>
    <slot />
  </section>
</template>

<style scoped>
.step {
  --control-size: 30px;
  --hit-target: 30px;
  display: grid;
  gap: var(--space-2);
}

.header {
  display: flex;
  align-items: center;
  gap: var(--space-1);
  min-width: 0;
}

/* Puts the arrow, not its hover background, on the line of the text. */
.back {
  margin-left: -4px;
}

.title {
  min-width: 0;
  margin: 0;
  overflow: hidden;
  font-size: inherit;
  font-weight: 600;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.step :deep(.about) {
  margin: 0 0 var(--space-1);
  color: var(--text-tertiary);
  font-size: 12px;
  line-height: 17px;
}

.step :deep(.label) {
  display: grid;
  gap: 6px;
  color: var(--text-secondary);
  font-size: 12px;
}

.step :deep(.field) {
  width: 100%;
  min-width: 0;
  height: var(--control-size);
  padding-inline: var(--space-2);
  border: 1px solid var(--border-default);
  border-radius: var(--radius-medium);
  outline: none;
  background: var(--bg-raised);
  color: var(--text-primary);
  font: inherit;
  font-size: var(--text-small);
  transition: border-color var(--duration-fast) var(--ease-out);
}

.step :deep(.field:focus) {
  border-color: var(--border-strong);
}

.step :deep(.field::placeholder) {
  color: var(--text-tertiary);
}
</style>
