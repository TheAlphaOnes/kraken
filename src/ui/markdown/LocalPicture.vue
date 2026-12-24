<script setup lang="ts">
import { shallowRef, watchEffect } from "vue";

/** A picture of the project. The page cannot open files by itself. */
const { source, name, load } = defineProps<{
  source: string;
  name: string;
  load: (source: string) => Promise<string>;
}>();

const address = shallowRef<string | null>(null);
const problem = shallowRef<string | null>(null);

watchEffect(async (onCleanup) => {
  let isStale = false;
  onCleanup(() => (isStale = true));
  try {
    const loaded = await load(source);
    if (isStale) return;
    address.value = loaded;
    problem.value = null;
  } catch (reason) {
    if (!isStale) problem.value = reason instanceof Error ? reason.message : String(reason);
  }
});
</script>

<template>
  <span v-if="problem" class="problem" :title="problem">{{ name || source }}</span>
  <img v-else-if="address" class="picture" :src="address" :alt="name" />
</template>

<style scoped>
.picture {
  max-width: 100%;
  border-radius: var(--radius-medium);
  vertical-align: middle;
}

.problem {
  color: var(--text-tertiary);
}
</style>
