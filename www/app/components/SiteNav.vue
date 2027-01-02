<script setup lang="ts">
import { authClient } from '~~/lib/auth-client'
import { REPOSITORY } from '../site'

/** Without the name of the app where that already stands large beside it. */
defineProps<{ isPlain?: boolean }>()

const session = authClient.useSession()
</script>

<template>
  <nav class="nav" aria-label="Website">
    <NuxtLink v-if="!isPlain" class="home" to="/"><span class="mark" aria-hidden="true" />KrakenCode</NuxtLink>
    <NuxtLink to="/docs">Docs</NuxtLink>
    <a class="star" :href="REPOSITORY" aria-label="Star KrakenCode on GitHub">
      <svg viewBox="0 0 24 24" width="13" height="13" fill="currentColor" aria-hidden="true">
        <path d="M12 2.6l2.9 6 6.6.9-4.8 4.6 1.2 6.6L12 17.6l-5.9 3.1 1.2-6.6L2.5 9.5l6.6-.9z" />
      </svg>
      <span>Star on GitHub</span>
    </a>
    <NuxtLink class="pill" to="/account">{{ session.data?.user ? 'Account' : 'Sign in' }}</NuxtLink>
  </nav>
</template>

<style scoped>
.nav {
  display: flex;
  align-items: center;
  gap: 20px;
  color: var(--text-secondary);
  font-size: 14px;
}

.nav a:not(.pill):hover {
  color: var(--text-primary);
}

.home {
  display: inline-flex;
  align-items: center;
  gap: 8px;
}

.star {
  display: inline-flex;
  align-items: center;
  gap: 6px;
  height: 28px;
  padding: 0 10px;
  border: 1px solid var(--border-default);
  border-radius: 14px;
  color: var(--text-secondary);
  font-size: 13px;
  transition:
    border-color 0.16s var(--ease),
    background-color 0.16s var(--ease),
    color 0.16s var(--ease);
}

.star svg {
  color: var(--accent-text);
}

.star:hover {
  border-color: var(--border-strong);
  background: var(--bg-hover);
  color: var(--text-primary);
}

@media (max-width: 560px) {
  .star span {
    display: none;
  }

  .star {
    padding: 0 8px;
  }
}

.pill {
  height: 34px;
  margin-left: auto;
  padding-inline: 16px;
}
</style>
