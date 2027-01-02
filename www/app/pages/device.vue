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
    checkProblem.value =
      'This code is not valid, has expired, or is for another sign-in. Check the code in KrakenCode and try again.'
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
  <main class="wall">
    <section class="tile words">
      <p class="home"><span class="mark" aria-hidden="true" />KrakenCode</p>
      <div class="step">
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
              <button class="pill main" type="submit" :disabled="cleanTyped.length < 4">Continue</button>
            </div>
          </form>

          <template v-else>
            <p class="code">{{ shownCode(codeInQuery) }}</p>
            <p v-if="signInProblem" class="problem" role="alert">{{ signInProblem }}</p>
            <button class="pill main" type="button" :disabled="signingIn" @click="signInWithGoogle">
              {{ signingIn ? 'Opening Google…' : 'Continue with Google' }}
            </button>
            <p class="say">
              By continuing you accept the <NuxtLink class="link" to="/terms">terms</NuxtLink> and the
              <NuxtLink class="link" to="/privacy">privacy policy</NuxtLink>.
            </p>
          </template>
        </template>

        <template v-else>
          <h1>Approve KrakenCode</h1>
          <p class="signed">
            Signed in as <strong>{{ session.user.name }}</strong><span v-if="session.user.email">
              · {{ session.user.email }}</span
            >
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
              <button class="pill main" type="submit" :disabled="cleanTyped.length < 4">Continue</button>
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
                <button class="pill main" type="button" :disabled="deciding" @click="decide('approve')">
                  {{ deciding ? 'Working…' : 'Approve' }}
                </button>
                <button class="pill" type="button" :disabled="deciding" @click="decide('deny')">Deny</button>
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
                  <button class="pill main" type="submit" :disabled="cleanTyped.length < 4">Continue</button>
                </div>
              </form>
            </template>
          </template>
        </template>
      </div>
    </section>
    <section class="tile view"><HairlineFigure name="dock" :landed="decision === 'approved'" /></section>
  </main>
</template>

<style scoped>
.words {
  grid-column: span 3;
  display: flex;
  flex-direction: column;
  min-height: calc(100svh - 2 * var(--gap));
  padding: 24px var(--pad) var(--pad);
}

.view {
  grid-column: span 3;
  display: grid;
  place-items: center;
  padding: 24px;
}

.view .figure {
  max-width: 640px;
}

.home {
  display: inline-flex;
  align-items: center;
  gap: 8px;
  color: var(--text-secondary);
  font-size: 14px;
}

.step {
  display: flex;
  flex-direction: column;
  align-items: flex-start;
  gap: 18px;
  margin-block: auto;
  padding-block: 32px;
}

h1 {
  font-size: clamp(28px, 2.9vw, 42px);
  font-weight: 500;
  letter-spacing: -0.03em;
  line-height: 1.12;
}

.about,
.signed,
.lead {
  max-width: 44ch;
  color: var(--text-secondary);
}

.signed strong,
.lead strong {
  color: var(--text-primary);
  font-weight: 500;
}

/* The same letters stand in the app, so they are the largest thing here. */
.code {
  font-family: var(--font-mono);
  font-size: clamp(34px, 4vw, 56px);
  letter-spacing: 0.06em;
  line-height: 1.2;
}

.hint,
.access,
.warn,
.label,
.problem {
  max-width: 48ch;
  font-size: 14px;
}

.hint,
.access ul {
  color: var(--text-secondary);
}

.label {
  color: var(--text-tertiary);
}

.warn {
  color: var(--text-warning);
}

.enter {
  display: grid;
  gap: 8px;
  width: 100%;
  max-width: 380px;
}

.row,
.actions {
  display: flex;
  gap: 8px;
}

.field {
  flex: 1;
  min-width: 0;
  height: 42px;
  padding: 0 18px;
  border: 0;
  border-radius: 21px;
  background: var(--bg-selected);
  color: var(--text-primary);
  font: 500 15px var(--font-mono);
  letter-spacing: 0.06em;
  text-transform: uppercase;
}

.field::placeholder {
  color: var(--text-tertiary);
}

@media (max-width: 1000px) {
  .words,
  .view {
    grid-column: span 6;
  }

  .words {
    min-height: 0;
  }

  .view .figure {
    max-width: 420px;
  }
}
</style>
