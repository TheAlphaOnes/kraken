<script setup lang="ts">
import WelcomeBanner from "../../ui/WelcomeBanner.vue";
import { useProjectStore } from "./project-store";

/** Shown by a view that has nothing to show without a project. The sidebar opens one. */
const projects = useProjectStore();
</script>

<template>
  <div v-if="projects.isReady" class="open-project">
    <WelcomeBanner />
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
  font-size: var(--text-small);
  text-align: center;
}

.problem {
  margin: 0;
  color: var(--text-danger);
}
</style>
