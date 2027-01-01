<script setup lang="ts">
import { computed, ref } from 'vue'
import { authClient } from '~~/lib/auth-client'

useHead({
  title: 'KrakenCode: build software that you know and trust',
  meta: [
    {
      name: 'description',
      content:
        'One harness for controlled software development. Work out the system with your agents, then let them build it, with every change in view.',
    },
  ],
  link: [{ rel: 'icon', type: 'image/png', href: '/icon.png' }],
})

const route = useRoute()
const { data: session, refresh } = await authClient.useSession(useFetch)

const signingIn = ref(false)
const signingOut = ref(false)
const signInFailed = ref(false)

const problem = computed(() => {
  const error = typeof route.query.error === 'string' ? route.query.error : ''
  if (error === 'access_denied') return 'Google sign-in was cancelled.'
  if (error === 'state_mismatch' || error === 'state_not_found') return 'The sign-in took too long. Try again.'
  if (error) return 'Could not sign in with Google. Try again.'
  return signInFailed.value ? 'Could not sign in with Google. Try again.' : ''
})

async function signInWithGoogle() {
  signingIn.value = true
  signInFailed.value = false
  const { error } = await authClient.signIn.social({
    provider: 'google',
    callbackURL: '/',
    errorCallbackURL: '/',
  })
  if (error) {
    signInFailed.value = true
    signingIn.value = false
  }
}

async function signOut() {
  signingOut.value = true
  await authClient.signOut()
  await refresh()
  signingOut.value = false
}
</script>

<template>
  <main>
    <p class="mark">KrakenCode</p>
    <h1>Build software that you know and trust.</h1>
    <p class="about">
      One harness for controlled software development. Work out the system with your agents, then let them build
      it, and keep every change in view.
    </p>
    <a class="link" href="https://github.com/TheAlphaOnes/kraken">See it on GitHub</a>

    <section class="account" aria-live="polite">
      <p v-if="problem" class="problem">{{ problem }}</p>
      <div v-if="session?.user" class="who">
        <p class="signed">
          Signed in as <strong>{{ session.user.name }}</strong><span v-if="session.user.email"> · {{ session.user.email }}</span>
        </p>
        <button class="quiet" type="button" :disabled="signingOut" @click="signOut">
          {{ signingOut ? 'Signing out…' : 'Sign out' }}
        </button>
      </div>
      <button v-else class="google" type="button" :disabled="signingIn" @click="signInWithGoogle">
        {{ signingIn ? 'Opening Google…' : 'Continue with Google' }}
      </button>
    </section>
  </main>
</template>

<style>
/* Brand colors, kept in step with src/styles/tokens.css and the Kraken theme. */
:root {
  color-scheme: dark;
  --bg: #0a0d18;
  --text: #e8ebf5;
  --muted: #a6a9c2;
  --faint: #8487a3;
  --accent: #d31f6b;
  --accent-hover: #da2a74;
  --accent-text: #f07ba6;
  --danger: #ff95a5;
  --border: rgba(157, 161, 211, 0.28);
  --border-strong: rgba(157, 161, 211, 0.5);
}

* {
  box-sizing: border-box;
}

html,
body {
  margin: 0;
  background: var(--bg);
  color: var(--text);
  font-family:
    -apple-system, BlinkMacSystemFont, 'Segoe UI', Inter, Roboto, Helvetica, Arial, sans-serif;
  -webkit-font-smoothing: antialiased;
}

main {
  min-height: 100dvh;
  max-width: 640px;
  margin: 0 auto;
  padding: 32px;
  display: flex;
  flex-direction: column;
  justify-content: center;
  align-items: flex-start;
  gap: 16px;
}

.mark {
  margin: 0;
  display: inline-flex;
  align-items: center;
  gap: 8px;
  font-size: 14px;
  font-weight: 600;
  letter-spacing: 0.01em;
  color: var(--muted);
}

.mark::before {
  content: '';
  width: 8px;
  height: 8px;
  border-radius: 50%;
  background: var(--accent);
}

h1 {
  margin: 0;
  font-size: clamp(32px, 6vw, 48px);
  line-height: 1.1;
  letter-spacing: -0.02em;
  font-weight: 650;
}

.about {
  margin: 0;
  max-width: 46ch;
  font-size: 18px;
  line-height: 1.55;
  color: var(--muted);
}

.link {
  color: var(--accent-text);
  font-size: 15px;
  text-decoration: none;
  border-bottom: 1px solid transparent;
}

.link:hover,
.link:focus-visible {
  border-bottom-color: currentColor;
  outline: none;
}

.account {
  margin-top: 12px;
  display: flex;
  flex-direction: column;
  align-items: flex-start;
  gap: 10px;
}

.who {
  display: flex;
  flex-direction: column;
  align-items: flex-start;
  gap: 10px;
}

.signed {
  margin: 0;
  font-size: 15px;
  color: var(--muted);
}

.signed strong {
  color: var(--text);
  font-weight: 600;
}

.google {
  height: 40px;
  padding: 0 18px;
  border: 0;
  border-radius: 10px;
  background: var(--accent);
  color: #fff;
  font: inherit;
  font-size: 15px;
  font-weight: 600;
  cursor: pointer;
  transition: background 140ms ease;
}

.google:hover:not(:disabled) {
  background: var(--accent-hover);
}

.google:focus-visible {
  outline: 2px solid var(--accent-text);
  outline-offset: 2px;
}

.google:disabled {
  opacity: 0.6;
  cursor: default;
}

.quiet {
  height: 34px;
  padding: 0 12px;
  border: 1px solid var(--border);
  border-radius: 8px;
  background: transparent;
  color: var(--muted);
  font: inherit;
  font-size: 14px;
  cursor: pointer;
  transition:
    color 140ms ease,
    border-color 140ms ease;
}

.quiet:hover:not(:disabled) {
  color: var(--text);
  border-color: var(--border-strong);
}

.quiet:focus-visible {
  outline: 2px solid var(--accent-text);
  outline-offset: 2px;
}

.quiet:disabled {
  opacity: 0.6;
  cursor: default;
}

.problem {
  margin: 0;
  font-size: 14px;
  color: var(--danger);
}
</style>
