<script setup lang="ts">
import { computed, nextTick, onMounted, ref, useTemplateRef } from 'vue'
import { authClient } from '~~/lib/auth-client'

useHead({
  title: 'Your data · KrakenCode',
  htmlAttrs: { lang: 'en' },
  meta: [{ name: 'robots', content: 'noindex' }],
  link: [{ rel: 'icon', type: 'image/png', href: '/icon.png' }],
})

const DAYS = 14
const KINDS = ['usage', 'performance', 'crash'] as const
const KIND_WORDS = { usage: 'Usage', performance: 'Performance', crash: 'Crashes' }

const route = useRoute()
// Only in the browser, because only it knows the day of the user.
const { data, error, status, refresh } = useFetch('/api/account', {
  server: false,
  query: { zone: import.meta.client ? Intl.DateTimeFormat().resolvedOptions().timeZone : 'UTC' },
})
const isSignedOut = computed(() => error.value?.statusCode === 401)

const isLeaving = ref(false)
const isSigningIn = ref(false)
const problem = ref('')
onMounted(() => {
  if (typeof route.query.error === 'string') {
    problem.value =
      route.query.error === 'access_denied'
        ? 'Google sign-in was cancelled.'
        : 'Could not sign in with Google. Try again.'
  }
})

async function signIn() {
  isSigningIn.value = true
  problem.value = ''
  const { error } = await authClient.signIn.social({
    provider: 'google',
    callbackURL: '/account',
    errorCallbackURL: '/account',
  })
  if (!error) return
  problem.value = 'Could not sign in with Google. Try again.'
  isSigningIn.value = false
}

async function signOut() {
  isLeaving.value = true
  problem.value = ''
  const { error } = await authClient.signOut()
  isLeaving.value = false
  if (error) problem.value = 'Could not sign out. Try again.'
  else await refresh()
}

/** The second step of deleting, in the place of the first. */
const isAsked = ref(false)
const isDeleting = ref(false)
const isDeleted = ref(false)
const keep = useTemplateRef<HTMLButtonElement>('keep')
const ask = useTemplateRef<HTMLButtonElement>('ask')

async function askToDelete(now: boolean) {
  isAsked.value = now
  problem.value = ''
  await nextTick()
  ;(now ? keep : ask).value?.focus()
}

async function deleteAll() {
  isDeleting.value = true
  problem.value = ''
  try {
    await $fetch('/api/account', { method: 'DELETE' })
  } catch {
    problem.value = 'Your data could not be deleted, and all of it is still there. Try again.'
    isDeleting.value = false
    return
  }
  isDeleted.value = true
  // The session is gone already. This takes its cookie out of the browser.
  await authClient.signOut()
  isAsked.value = false
  isDeleting.value = false
  await refresh()
}

const day = (value: string | Date) =>
  new Date(value).toLocaleDateString('en', { day: 'numeric', month: 'short', year: 'numeric' })
const moment = (value: string | Date) =>
  new Date(value).toLocaleString('en', { day: 'numeric', month: 'short', hour: 'numeric', minute: '2-digit' })
const many = (count: number, word: string) => `${count.toLocaleString('en')} ${word}${count === 1 ? '' : 's'}`

/** The last days as they are for the user, also those without a report. */
const ledger = computed(() => {
  const counts = data.value?.days
  if (!counts) return undefined
  const days = Array.from({ length: DAYS }, (_, i) => {
    const date = new Date()
    date.setDate(date.getDate() - (DAYS - 1 - i))
    return date
  })
  // Sweden writes a day as the database does: 2027-01-02.
  const keys = days.map((date) => date.toLocaleDateString('sv'))
  return {
    days: days.map((date) => date.toLocaleDateString('en', { day: 'numeric', month: 'short' })),
    rows: (['performance', 'usage', 'crash'] as const).map((kind) => ({
      name: kind,
      counts: keys.map((key) => counts[kind][key] ?? 0),
    })),
  }
})
const total = computed(() => (data.value ? KINDS.reduce((sum, kind) => sum + data.value!.totals[kind], 0) : 0))

/** What a browser or the app calls itself, in words. */
function placeOf(agent: string | null) {
  if (!agent) return 'Unknown'
  const system = /Mac OS X|Macintosh/.test(agent)
    ? 'Mac'
    : /Windows/.test(agent)
      ? 'Windows'
      : /Android/.test(agent)
        ? 'Android'
        : /iPhone|iPad/.test(agent)
          ? 'iPhone or iPad'
          : /Linux/.test(agent)
            ? 'Linux'
            : ''
  const program = /Edg\//.test(agent)
    ? 'Edge'
    : /Firefox\//.test(agent)
      ? 'Firefox'
      : /Chrome\//.test(agent)
        ? 'Chrome'
        : /Safari\//.test(agent)
          ? 'Safari'
          : ''
  return [program, system].filter(Boolean).join(' on ') || agent.slice(0, 40)
}

const shownKind = ref<(typeof KINDS)[number]>('usage')
const rows = computed(() => {
  const reports = data.value?.reports
  if (!reports) return []
  const common = (row: { id: string; createdAt: string; appVersion: string; platform: string }) => ({
    id: row.id,
    at: moment(row.createdAt),
    from: `${row.appVersion} · ${row.platform}`,
  })
  if (shownKind.value === 'usage') {
    return reports.usage.map((row) => ({
      ...common(row),
      what: [row.name.replaceAll('_', ' '), ...Object.values(row.props ?? {}).map(String)].join(' · '),
      more: '',
    }))
  }
  if (shownKind.value === 'performance') {
    return reports.performance.map((row) => ({
      ...common(row),
      what: [
        row.memoryMb !== null && `${Math.round(row.memoryMb)} MB`,
        row.cpuPercent !== null && `${row.cpuPercent}% processor`,
        many(row.freezes, 'freeze'),
        row.longestFreezeMs > 0 && `longest ${row.longestFreezeMs} ms`,
        many(row.agents, 'agent'),
        row.startMs !== null && `start ${row.startMs} ms`,
        row.minutes !== null && `over ${many(row.minutes, 'minute')}`,
      ]
        .filter(Boolean)
        .join(' · '),
      more: '',
    }))
  }
  return reports.crash.map((row) => ({ ...common(row), what: row.message, more: row.stack ?? '' }))
})
</script>

<template>
  <main class="wall">
    <template v-if="data">
      <section class="tile who">
        <NuxtLink class="home" to="/"><span class="mark" aria-hidden="true" />KrakenCode</NuxtLink>
        <div class="person">
          <img
            v-if="data.user.image"
            class="face"
            :src="data.user.image"
            alt=""
            width="64"
            height="64"
            referrerpolicy="no-referrer"
          />
          <h1 class="title">
            {{ data.user.name }}<span>{{ data.user.email }}</span>
          </h1>
          <p class="say">Everything KrakenCode has about you is on this page.</p>
          <div class="actions">
            <a class="pill main" href="/api/account/export" download>Download all of it</a>
            <button class="pill" type="button" :disabled="isLeaving" @click="signOut">
              {{ isLeaving ? 'Signing out…' : 'Sign out' }}
            </button>
          </div>
          <p v-if="problem && !isAsked" class="problem" role="alert">{{ problem }}</p>
        </div>
      </section>

      <section class="tile field">
        <HairlineFigure v-if="total" name="ledger" :data="ledger" />
        <HairlineFigure v-else name="dock" />
        <p class="say caption">
          <template v-if="total"
            ><b>{{ many(total, 'report') }} from your app.</b> Here are the last {{ DAYS }} days, one bar for
            each.</template
          >
          <template v-else
            ><b>No reports yet.</b> They show up here once your app, signed in as you, sends some.</template
          >
        </p>
      </section>

      <section class="tile fact">
        <h2 class="head">From Google</h2>
        <dl>
          <div>
            <dt>Name</dt>
            <dd>{{ data.user.name }}</dd>
          </div>
          <div>
            <dt>Email</dt>
            <dd>{{ data.user.email }}{{ data.user.emailVerified ? '' : ' (not verified)' }}</dd>
          </div>
          <div>
            <dt>Picture</dt>
            <dd>{{ data.user.image ? 'The address of it' : 'None' }}</dd>
          </div>
          <div>
            <dt>Here since</dt>
            <dd>{{ day(data.user.createdAt) }}</dd>
          </div>
          <div v-for="login in data.logins" :key="login.accountId">
            <dt>Google ID</dt>
            <dd class="mono">{{ login.accountId }}</dd>
          </div>
        </dl>
        <p v-if="data.logins.some((login) => login.tokens.length)" class="say small">
          Google also gave us sign-in tokens ({{ data.logins.flatMap((login) => login.tokens).join(', ') }}). They can
          only tell who you are, so we name them here and never show them.
        </p>
      </section>

      <section class="tile fact">
        <h2 class="head">Where you are signed in</h2>
        <ul>
          <li v-for="one in data.sessions" :key="one.id">
            <span>{{ placeOf(one.userAgent) }}<em v-if="one.isThis">This one</em></span>
            <span class="mono faint">{{ [one.ipAddress, day(one.createdAt)].filter(Boolean).join(' · ') }}</span>
          </li>
        </ul>
        <p v-if="data.approvalCodes" class="say small">
          And {{ many(data.approvalCodes, 'code') }} from approving the app.
        </p>
      </section>

      <section class="tile fact">
        <h2 class="head">Computers that sent reports</h2>
        <ul v-if="data.devices.length">
          <li v-for="one in data.devices" :key="one.id">
            <span>{{ one.platform }}</span>
            <span class="mono faint"
              >{{ one.id.slice(0, 8) }} · {{ many(one.count, 'report') }} · {{ day(one.last) }}</span
            >
          </li>
        </ul>
        <p v-else class="say">None yet.</p>
        <p class="say small">
          The letters are a random name that the app gave itself. They say nothing about the computer.
        </p>
      </section>

      <section class="tile reports">
        <div class="top">
          <h2 class="head">Every report, as we keep it</h2>
          <div class="kinds" role="group" aria-label="Kind of report">
            <button
              v-for="kind in KINDS"
              :key="kind"
              type="button"
              :aria-pressed="shownKind === kind"
              @click="shownKind = kind"
            >
              {{ KIND_WORDS[kind] }} <span class="mono">{{ data.totals[kind].toLocaleString('en') }}</span>
            </button>
          </div>
        </div>
        <ul v-if="rows.length" class="rows">
          <li v-for="row in rows" :key="row.id">
            <span class="mono faint">{{ row.at }}</span>
            <details v-if="row.more">
              <summary>{{ row.what }}</summary>
              <pre class="mono">{{ row.more }}</pre>
            </details>
            <span v-else class="what">{{ row.what }}</span>
            <span class="mono faint">{{ row.from }}</span>
          </li>
        </ul>
        <p v-else class="say">{{ shownKind === 'crash' ? 'No crashes. Good.' : 'Nothing of this kind yet.' }}</p>
        <p v-if="data.totals[shownKind] > rows.length" class="say small">
          The newest {{ rows.length }}. The download has all {{ data.totals[shownKind].toLocaleString('en') }}.
        </p>
      </section>

      <section class="tile glass"><HairlineFigure name="cloche" /></section>
      <section class="tile never">
        <h2 class="say large">
          <b>What we never get.</b> Your code, your chats, your projects, your prompts, and the logins of your agents.
        </h2>
        <p class="say">
          Reports that your app sent while you were signed out carry no name, so we can't tell which are yours, and they
          are not on this page. To send none, turn them off in the app: Settings → Improve KrakenCode.
        </p>
      </section>

      <section class="tile delete" aria-labelledby="delete-title">
        <div>
          <h2 id="delete-title" class="head">{{ isAsked ? 'Delete everything now?' : 'Delete my data' }}</h2>
          <p class="say">
            {{
              isAsked
                ? 'Your account, all sign-ins and every report with your name go at once. Nobody can bring them back.'
                : 'Your account and every report with your name. The app works on without it, and your chats stay on your computer.'
            }}
          </p>
          <p v-if="isAsked && problem" class="problem" role="alert">{{ problem }}</p>
        </div>
        <div class="actions">
          <template v-if="isAsked">
            <button ref="keep" class="pill" type="button" :disabled="isDeleting" @click="askToDelete(false)">
              Keep it
            </button>
            <button class="pill danger" type="button" :disabled="isDeleting" @click="deleteAll">
              {{ isDeleting ? 'Deleting…' : 'Delete everything' }}
            </button>
          </template>
          <button v-else ref="ask" class="pill" type="button" @click="askToDelete(true)">Delete my data…</button>
        </div>
      </section>
    </template>

    <template v-else>
      <section class="tile who tall">
        <NuxtLink class="home" to="/"><span class="mark" aria-hidden="true" />KrakenCode</NuxtLink>
        <div v-if="isSignedOut" class="person">
          <template v-if="isDeleted">
            <h1 class="title" role="status">Deleted.<span>Your account and its reports are gone.</span></h1>
            <p class="say">
              The sign-in of your app ended too, so reports that it still sends carry no name. To send none: Settings →
              Improve KrakenCode.
            </p>
          </template>
          <template v-else>
            <h1 class="title">Sign in.<span>See all that we have about you.</span></h1>
            <p class="say">Look at it, take a copy, or delete it. KrakenCode works just the same without an account.</p>
          </template>
          <div class="actions">
            <button class="pill main" type="button" :disabled="isSigningIn" @click="signIn">
              {{ isSigningIn ? 'Opening Google…' : 'Continue with Google' }}
            </button>
          </div>
          <p class="say terms">
            By continuing you accept the <NuxtLink class="link" to="/terms">terms</NuxtLink> and the
            <NuxtLink class="link" to="/privacy">privacy policy</NuxtLink>.
          </p>
          <p v-if="problem" class="problem" role="alert">{{ problem }}</p>
        </div>
        <div v-else-if="error && status !== 'pending'" class="person">
          <h1 class="title">Your data could not be read.</h1>
          <p class="say">The server did not answer as it should. Nothing of yours has changed.</p>
          <div class="actions"><button class="pill main" type="button" @click="refresh()">Try again</button></div>
        </div>
        <div v-else class="person"><p class="say" role="status">Collecting your data…</p></div>
      </section>
      <section class="tile field tall"><HairlineFigure name="cloche" /></section>
    </template>
    <SiteFooter />
  </main>
</template>

<style scoped>
.who {
  grid-column: span 2;
  display: flex;
  flex-direction: column;
  gap: 40px;
  min-height: 520px;
  padding: 24px var(--pad) var(--pad);
}

.tall {
  min-height: calc(100svh - 2 * var(--gap));
}

.home {
  display: inline-flex;
  align-items: center;
  align-self: flex-start;
  gap: 8px;
  color: var(--text-secondary);
  font-size: 14px;
}

.home:hover {
  color: var(--text-primary);
}

.person {
  display: grid;
  gap: 20px;
  margin-block: auto;
}

.face {
  border-radius: 50%;
}

.title {
  font-size: clamp(28px, 2.6vw, 40px);
  font-weight: 500;
  letter-spacing: -0.03em;
  line-height: 1.12;
  overflow-wrap: anywhere;
}

.title span {
  display: block;
  color: var(--text-secondary);
}

.title:has(+ .say) span {
  font-size: 0.62em;
  letter-spacing: -0.01em;
  line-height: 1.5;
}

.tall .title span {
  font-size: inherit;
  letter-spacing: inherit;
  line-height: inherit;
}

.actions {
  display: flex;
  flex-wrap: wrap;
  gap: 8px;
}

.field {
  grid-column: span 4;
  display: grid;
  place-items: center;
  padding: 0 24px 56px;
}

.field .figure {
  max-width: 820px;
}

.field.tall .figure {
  max-width: 680px;
}

.caption {
  position: absolute;
  right: 24px;
  bottom: 28px;
  left: 24px;
  text-align: center;
}

.fact {
  grid-column: span 2;
  display: flex;
  flex-direction: column;
  gap: 20px;
  padding: 32px;
}

.head {
  font-size: 16px;
  font-weight: 500;
}

.fact dl,
.fact ul {
  display: grid;
  gap: 14px;
}

.fact dl > div {
  display: grid;
  grid-template-columns: 6.5em minmax(0, 1fr);
  gap: 12px;
}

dt,
.faint {
  color: var(--text-tertiary);
}

dd {
  overflow-wrap: anywhere;
}

dd.mono {
  align-self: center;
}

.fact li {
  display: grid;
  gap: 2px;
}

.fact em {
  margin-left: 8px;
  color: var(--accent-text);
  font-size: 13px;
  font-style: normal;
}

.small {
  margin-top: auto;
  font-size: 13px;
}

.reports {
  display: grid;
  gap: 20px;
  padding: 32px;
}

.top {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  justify-content: space-between;
  gap: 16px;
}

.kinds {
  display: flex;
  flex-wrap: wrap;
  gap: 4px;
}

.kinds button {
  height: 34px;
  padding: 0 14px;
  border: 0;
  border-radius: 17px;
  background: none;
  color: var(--text-secondary);
  font: inherit;
  font-size: 14px;
  white-space: nowrap;
  cursor: pointer;
  transition: background-color 0.16s var(--ease);
}

.kinds button:hover {
  background: var(--bg-hover);
}

.kinds button[aria-pressed='true'] {
  background: var(--bg-selected);
  color: var(--text-primary);
}

.rows {
  max-height: 440px;
  overflow-y: auto;
}

.rows li {
  display: grid;
  grid-template-columns: 11em minmax(0, 1fr) auto;
  align-items: baseline;
  gap: 16px;
  padding-block: 9px;
  border-top: 1px solid var(--border-default);
  font-size: 14px;
}

.what,
summary {
  overflow-wrap: anywhere;
}

summary {
  cursor: pointer;
}

pre {
  margin: 10px 0 0;
  color: var(--text-secondary);
  white-space: pre-wrap;
  overflow-wrap: anywhere;
}

.glass {
  grid-column: span 2;
  display: grid;
  place-items: center;
  padding: 20px;
}

.never {
  grid-column: span 4;
  display: grid;
  align-content: center;
  gap: 20px;
  padding: var(--pad);
}

.delete {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  justify-content: space-between;
  gap: 20px var(--pad);
  padding: 32px;
}

.delete .say {
  max-width: 40em;
  margin-top: 6px;
}

.delete .problem {
  margin-top: 6px;
}

.danger {
  color: var(--text-danger);
}

.terms {
  font-size: 13px;
}

.large {
  max-width: 24em;
  font-size: clamp(22px, 2.2vw, 32px);
  font-weight: 400;
  letter-spacing: -0.02em;
  line-height: 1.28;
}

.never p {
  max-width: 44em;
}

@media (max-width: 1000px) {
  .who,
  .field,
  .fact,
  .glass,
  .never {
    grid-column: span 6;
  }

  .who,
  .tall {
    min-height: 0;
  }

  .glass .figure {
    max-width: 420px;
  }

  .rows li {
    grid-template-columns: minmax(0, 1fr);
    gap: 2px;
  }
}
</style>
