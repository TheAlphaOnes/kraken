<script setup lang="ts">
import { User } from "reicon-vue";
import kraken from "../../../src-tauri/icons/128x128.png";

/** How a commit looks on GitHub with this choice. */
const { isCredited } = defineProps<{ isCredited: boolean }>();
</script>

<template>
  <p class="commit">
    <span class="faces" aria-hidden="true">
      <span class="face"><User :size="12" /></span>
      <img v-if="isCredited" class="face" :src="kraken" alt="" />
    </span>
    <span v-if="isCredited"><b>You</b> and <b>KrakenCode</b> committed</span>
    <span v-else><b>You</b> committed, with the credit that the agent adds by itself</span>
  </p>
</template>

<style scoped>
.commit {
  display: flex;
  align-items: center;
  gap: var(--space-2);
  min-height: 32px;
  margin: 0;
  color: var(--text-tertiary);
  font-size: 12px;
}

.commit b {
  color: var(--text-secondary);
  font-weight: 500;
}

.faces {
  display: flex;
}

.face {
  display: grid;
  place-items: center;
  width: 20px;
  height: 20px;
  border-radius: 50%;
  background: var(--bg-selected);
  color: var(--text-secondary);
}

/* The ring is the gap between the two. */
.face + .face {
  margin-left: -6px;
  background: var(--bg-panel);
  box-shadow: 0 0 0 2px var(--bg-panel);
}
</style>
