<script setup lang="ts">
import { LEGAL, REPOSITORY, TAOHQ } from '../site'
</script>

<template>
  <footer class="tile foot">
    <span>KrakenCode by <a :href="TAOHQ">taohq</a></span>
    <nav aria-label="More">
      <NuxtLink to="/docs">Docs</NuxtLink>
      <NuxtLink v-for="page in LEGAL" :key="page.to" :to="page.to">{{ page.label }}</NuxtLink>
      <NuxtLink to="/account">Your data</NuxtLink>
      <a :href="REPOSITORY">GitHub</a>
      <a :href="`${REPOSITORY}/releases`">Releases</a>
    </nav>
  </footer>
</template>

<style scoped>
.foot {
  display: flex;
  flex-wrap: wrap;
  justify-content: space-between;
  gap: 12px 24px;
  padding: 24px var(--pad);
  color: var(--text-tertiary);
  font-size: 14px;
}

nav {
  display: flex;
  flex-wrap: wrap;
  gap: 8px 20px;
}

a:hover {
  color: var(--text-primary);
}
</style>
