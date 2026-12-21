<script setup lang="ts">
import Button from "../../ui/Button.vue";
import WelcomeBanner from "../../ui/WelcomeBanner.vue";
import { useProjectStore } from "./project-store";

/** Shown by a view that has nothing to show without a project. */
const { text } = defineProps<{ text: string }>();

const projects = useProjectStore();
</script>

<template>
  <div v-if="projects.isReady" class="open-project">
    <WelcomeBanner />
    <slot />
    <p class="text">{{ text }}</p>
    <Button variant="primary" @click="projects.choose">Open a folder</Button>
    <p v-if="projects.error" class="problem" role="alert">{{ projects.error }}</p>
  </div>
</template>

<style scoped>
.open-project {
  display: grid;
  place-content: center;
  justify-items: center;
  gap: var(--space-3);
  height: 100%;
  padding: var(--space-6);
  color: var(--text-secondary);
  font-size: var(--text-small);
  text-align: center;
}

.text,
.problem {
  margin: 0;
}

.problem {
  color: var(--text-danger);
}
</style>
