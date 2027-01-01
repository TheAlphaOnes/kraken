<script setup lang="ts">
const { title, description } = defineProps<{ title: string; description?: string }>();
</script>

<template>
  <div class="row">
    <div class="text">
      <slot name="title">
        <p class="title">{{ title }}</p>
      </slot>
      <p v-if="description" class="description">{{ description }}</p>
    </div>
    <slot />
  </div>
</template>

<style scoped>
.row {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: var(--space-2) var(--space-6);
  min-height: 40px;
  padding-block: 6px;
  font-size: var(--text-small);
}

/* Beside something wide it would be a narrow column, so that goes below it. */
.text {
  flex: 1 1 180px;
  min-width: 0;
}

.title,
.description {
  margin: 0;
}

.description {
  color: var(--text-tertiary);
  font-size: 12px;
}
</style>
