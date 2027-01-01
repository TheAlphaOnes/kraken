<script setup lang="ts">
import { computed, ref, watch } from 'vue'
import { authClient } from '~~/lib/auth-client'

useHead({
  title: 'Approve KrakenCode sign-in',
  link: [{ rel: 'icon', type: 'image/png', href: '/icon.png' }],
})

const APP_CLIENT_ID = 'krakencode-desktop'
const SCOPE_WORDS: Record<string, string> = {
  openid: 'Sign you in',
  profile: 'Your name and picture',
  email: 'Your email address',
}
const KNOWN_CLIENTS: Record<string, string> = {
  [APP_CLIENT_ID]: 'KrakenCode',
}

const route = useRoute()
const router = useRouter()
const { data: session } = await authClient.useSession(useFetch)

const typedCode = ref('')
const signingIn = ref(false)
const signInFailed = ref(false)
const isChecking = ref(false)
const checkProblem = ref('')
const details = ref<{ userCode: string; clientId: string; scope: string } | null>(null)
const deciding = ref(false)
const decideProblem = ref('')
const decision = ref<'approved' | 'denied' | ''>('')

function cleanCode(value: string): string {
  return value.replace(/[^a-zA-Z0-9]/g, '').toUpperCase()
}

function shownCode(value: string): string {
  const clean = cleanCode(value)
  return clean.length === 8 ? `${clean.slice(0, 4)}-${clean.slice(4)}` : clean
}

const codeInQuery = computed(() => {
  const value = Array.isArray(route.query.user_code) ? route.query.user_code[0] : route.query.user_code
  return typeof value === 'string' ? cleanCode(value) : ''
})

const cleanTyped = computed(() => cleanCode(typedCode.value))

const signInProblem = computed(() => {
  const error = typeof route.query.error === 'string' ? route.query.error : ''
  if (error === 'access_denied') return 'Google sign-in was cancelled.'
  if (error === 'state_mismatch' || error === 'state_not_found') return 'The sign-in took too long. Try again.'
  if (error) return 'Could not sign in with Google. Try again.'
  return signInFailed.value ? 'Could not sign in with Google. Try again.' : ''
})

const scopeWords = computed(() =>
  (details.value?.scope ?? '')
    .split(/\s+/)
    .filter(Boolean)
    .map((word) => SCOPE_WORDS[word] ?? word),
)

const appName = computed(() => (details.value ? (KNOWN_CLIENTS[details.value.clientId] ?? 'An unknown app') : ''))

async function signInWithGoogle() {
  signingIn.value = true
  signInFailed.value = false
  const target = codeInQuery.value ? `/device?user_code=${encodeURIComponent(codeInQuery.value)}` : '/device'
  const { error } = await authClient.signIn.social({
    provider: 'google',
    callbackURL: target,
    errorCallbackURL: target,
  })
  if (error) {
    signInFailed.value = true
    signingIn.value = false
  }
}

async function checkCode(raw: string) {
  const code = cleanCode(raw)
  if (!session.value?.user || !code) return
  isChecking.value = true
  details.value = null
  checkProblem.value = ''
  decideProblem.value = ''
  decision.value = ''
  const result = await authClient.device({ query: { user_code: code } })
  const data = result.data as { client_id?: string; scope?: string; status?: string } | null
  isChecking.value = false
  if (result.error || !data?.client_id) {
    checkProblem.value = 'This code is not valid, has expired, or is for another sign-in. Check the code in KrakenCode and try again.'
    return
  }
  if (data.client_id !== APP_CLIENT_ID) {
    checkProblem.value = 'This sign-in is not from KrakenCode.'
    return
  }
  if (data.status === 'approved' || data.status === 'denied') {
    checkProblem.value = 'This code was already used. Start again from KrakenCode.'
    return
  }
  details.value = { userCode: code, clientId: data.client_id, scope: data.scope ?? '' }
}

function submitCode() {
  const code = cleanTyped.value
  if (!code) return
  typedCode.value = ''
  if (cleanCode(codeInQuery.value) === code) {
    if (session.value?.user) void checkCode(code)
    return
  }
  void router.replace({ path: '/device', query: { user_code: code } })
}

async function decide(action: 'approve' | 'deny') {
  if (!details.value || deciding.value) return
  deciding.value = true
  decideProblem.value = ''
  const call =
    action === 'approve'
      ? authClient.device.approve({ userCode: details.value.userCode })
      : authClient.device.deny({ userCode: details.value.userCode })
  const { error } = await call
  deciding.value = false
  if (error) {
    decideProblem.value =
      action === 'approve'
        ? 'Could not approve this sign-in. The code may have expired; start again from KrakenCode.'
        : 'Could not deny this sign-in. Try again.'
    return
  }
  decision.value = action === 'approve' ? 'approved' : 'denied'
}

watch(
  [() => session.value?.user?.id, codeInQuery],
  ([userId, code]) => {
    if (!import.meta.client || decision.value) return
    if (userId && code) void checkCode(code)
  },
  { immediate: true },
)
</script>

<template>
  <main>
    <p class="mark">KrakenCode</p>

    <template v-if="decision === 'approved'">
      <h1>You're signed in</h1>
      <p class="about">KrakenCode is signed in on your device. You can close this tab and go back to the app.</p>
    </template>

    <template v-else-if="decision === 'denied'">
      <h1>Request denied</h1>
      <p class="about">KrakenCode was not signed in. You can close this tab.</p>
    </template>

    <template v-else-if="!session?.user">
      <h1>Approve KrakenCode</h1>
      <p class="about">Sign in with Google, then approve the code shown in the KrakenCode app.</p>

      <form v-if="!codeInQuery" class="enter" @submit.prevent="submitCode">
        <label class="label" for="code">Code shown in KrakenCode</label>
        <div class="row">
          <input
            id="code"
            v-model="typedCode"
            class="field"
            name="code"
            type="text"
            placeholder="ABCD-EFGH"
            autocomplete="off"
            autocapitalize="characters"
            spellcheck="false"
          />
          <button class="primary" type="submit" :disabled="cleanTyped.length < 4">Continue</button>
        </div>
      </form>

      <template v-else>
        <p class="code">{{ shownCode(codeInQuery) }}</p>
        <p v-if="signInProblem" class="problem" role="alert">{{ signInProblem }}</p>
        <button class="primary" type="button" :disabled="signingIn" @click="signInWithGoogle">
          {{ signingIn ? 'Opening Google…' : 'Continue with Google' }}
        </button>
      </template>
    </template>

    <template v-else>
      <h1>Approve KrakenCode</h1>
      <p class="signed">
        Signed in as <strong>{{ session.user.name }}</strong><span v-if="session.user.email"> · {{ session.user.email }}</span>
      </p>

      <form v-if="!codeInQuery" class="enter" @submit.prevent="submitCode">
        <label class="label" for="code">Code shown in KrakenCode</label>
        <div class="row">
          <input
            id="code"
            v-model="typedCode"
            class="field"
            name="code"
            type="text"
            placeholder="ABCD-EFGH"
            autocomplete="off"
            autocapitalize="characters"
            spellcheck="false"
          />
          <button class="primary" type="submit" :disabled="cleanTyped.length < 4">Continue</button>
        </div>
      </form>

      <template v-else>
        <p v-if="isChecking" class="about" role="status">Checking the code…</p>

        <template v-else-if="details">
          <p class="lead">
            <strong>{{ appName }}</strong> on another device wants to sign in to your account.
          </p>
          <p class="code">{{ shownCode(details.userCode) }}</p>
          <p class="hint">Check that this code is the one showing in KrakenCode on your computer.</p>

          <div v-if="scopeWords.length" class="access">
            <p class="label">It will get</p>
            <ul>
              <li v-for="word in scopeWords" :key="word">{{ word }}</li>
            </ul>
          </div>

          <p class="warn">
            Only approve if this code is in KrakenCode right now on a device you have. Never approve a code someone
            sent you.
          </p>
          <p v-if="decideProblem" class="problem" role="alert">{{ decideProblem }}</p>

          <div class="actions">
            <button class="primary" type="button" :disabled="deciding" @click="decide('approve')">
              {{ deciding ? 'Working…' : 'Approve' }}
            </button>
            <button class="quiet" type="button" :disabled="deciding" @click="decide('deny')">Deny</button>
          </div>
        </template>

        <template v-else>
          <p v-if="checkProblem" class="problem" role="alert">{{ checkProblem }}</p>
          <form class="enter" @submit.prevent="submitCode">
            <label class="label" for="code">Try another code</label>
            <div class="row">
              <input
                id="code"
                v-model="typedCode"
                class="field"
                name="code"
                type="text"
                placeholder="ABCD-EFGH"
                autocomplete="off"
                autocapitalize="characters"
                spellcheck="false"
              />
              <button class="primary" type="submit" :disabled="cleanTyped.length < 4">Continue</button>
            </div>
          </form>
        </template>
      </template>
    </template>
  </main>
</template>

<style scoped>
main {
  min-height: 100dvh;
  max-width: 560px;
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
  font-size: clamp(28px, 5vw, 38px);
  line-height: 1.15;
  letter-spacing: -0.02em;
  font-weight: 650;
}

.about,
.signed,
.lead {
  margin: 0;
  max-width: 46ch;
  font-size: 16px;
  line-height: 1.55;
  color: var(--muted);
}

.signed strong,
.lead strong {
  color: var(--text);
  font-weight: 600;
}

.code {
  margin: 4px 0;
  padding: 10px 16px;
  border: 1px solid var(--border);
  border-radius: 10px;
  background: var(--raised);
  color: var(--text);
  font-family: ui-monospace, SFMono-Regular, Menlo, monospace;
  font-size: 26px;
  letter-spacing: 0.14em;
}

.hint {
  margin: 0;
  font-size: 14px;
  color: var(--muted);
}

.warn {
  margin: 0;
  max-width: 48ch;
  font-size: 14px;
  line-height: 1.5;
  color: var(--warning);
}

.access {
  display: flex;
  flex-direction: column;
  gap: 4px;
}

.label {
  margin: 0;
  font-size: 13px;
  color: var(--faint);
}

.access ul {
  margin: 0;
  padding-left: 18px;
  font-size: 14px;
  line-height: 1.5;
  color: var(--muted);
}

.enter {
  display: flex;
  flex-direction: column;
  gap: 8px;
  width: 100%;
  max-width: 360px;
}

.row {
  display: flex;
  gap: 8px;
}

.field {
  flex: 1;
  min-width: 0;
  height: 40px;
  padding: 0 12px;
  border: 1px solid var(--border);
  border-radius: 10px;
  background: var(--raised);
  color: var(--text);
  font: inherit;
  font-size: 15px;
  letter-spacing: 0.08em;
  text-transform: uppercase;
}

.field::placeholder {
  color: var(--faint);
  letter-spacing: 0.08em;
}

.field:focus-visible {
  outline: 2px solid var(--accent-text);
  outline-offset: 2px;
}

.primary {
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

.primary:hover:not(:disabled) {
  background: var(--accent-hover);
}

.primary:focus-visible {
  outline: 2px solid var(--accent-text);
  outline-offset: 2px;
}

.primary:disabled {
  opacity: 0.6;
  cursor: default;
}

.quiet {
  height: 40px;
  padding: 0 14px;
  border: 1px solid var(--border);
  border-radius: 10px;
  background: transparent;
  color: var(--muted);
  font: inherit;
  font-size: 15px;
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

.actions {
  display: flex;
  gap: 8px;
  margin-top: 4px;
}

.problem {
  margin: 0;
  font-size: 14px;
  color: var(--danger);
}
</style>
