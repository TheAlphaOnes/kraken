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
    <a :href="REPOSITORY">GitHub</a>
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

.pill {
  height: 34px;
  margin-left: auto;
  padding-inline: 16px;
}
</style>
