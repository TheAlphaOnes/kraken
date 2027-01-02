<script setup lang="ts">
import { computed, onMounted, ref } from 'vue'

const REPOSITORY = 'https://github.com/TheAlphaOnes/kraken'
const ABOUT =
  'A desktop app where you design your system, hand it to the coding agents you already use, and know what changed.'

useHead({
  title: 'KrakenCode. Build software you know and trust.',
  htmlAttrs: { lang: 'en' },
  meta: [
    { name: 'description', content: ABOUT },
    { property: 'og:title', content: 'KrakenCode' },
    { property: 'og:description', content: ABOUT },
    { property: 'og:image', content: 'https://kraken.taohq.org/app.webp' },
  ],
  link: [{ rel: 'icon', type: 'image/png', href: '/icon.png' }],
})

const { data: release } = await useFetch('/api/release')

/** Where the visitor is, for the first button. Known only in the browser. */
const system = ref<'mac' | 'windows' | 'linux' | null>(null)
onMounted(() => {
  const agent = navigator.userAgent
  if (/iPhone|iPad|Android/.test(agent) || navigator.maxTouchPoints > 1) return
  system.value = /Mac/.test(agent) ? 'mac' : /Windows/.test(agent) ? 'windows' : /Linux/.test(agent) ? 'linux' : null
})

const installer = computed(() => {
  const files = release.value?.files
  if (!files || !system.value) return null
  return { mac: files.dmg, windows: files.exe, linux: files.appImage }[system.value]
})
const SYSTEMS = { mac: 'Mac', windows: 'Windows', linux: 'Linux' }

const downloads = computed(() => {
  const files = release.value?.files
  const some = (list: { name: string; href: string | null | undefined }[]) =>
    list.flatMap(({ name, href }) => (href ? [{ name, href }] : []))
  return [
    { system: 'macOS', note: 'Apple silicon', files: some([{ name: '.dmg', href: files?.dmg }]) },
    {
      system: 'Windows',
      note: 'x64',
      files: some([
        { name: '.exe', href: files?.exe },
        { name: '.msi', href: files?.msi },
      ]),
    },
    {
      system: 'Linux',
      note: 'x64',
      files: some([
        { name: '.AppImage', href: files?.appImage },
        { name: '.deb', href: files?.deb },
        { name: '.rpm', href: files?.rpm },
      ]),
    },
  ]
})

const STEPS = [
  {
    figure: 'plan',
    title: 'Design it.',
    text: 'Draw the system before anyone writes it. Your drawings are files in the project, so agents read them, and change them with you.',
  },
  {
    figure: 'drawers',
    title: 'Build it.',
    text: 'Give a chat its own copy of the project. Ten agents can work at once, and none of them walks over another.',
  },
  {
    figure: 'sheets',
    title: 'Know it.',
    text: 'Pull out each file that changed. Comment on a line, send it back, or commit only the parts you understood.',
  },
] as const

const DESK = [
  { title: 'Steer.', text: 'Correct an agent in the middle of its reply.' },
  { title: 'Delegate.', text: 'One agent hands work to another, and you can talk to both.' },
  { title: 'Toolbox.', text: 'Set up MCP servers and skills once, for every agent.' },
  { title: 'GitHub.', text: 'Pull requests, checks and issues without leaving.' },
  { title: 'Terminal.', text: 'Fast, on the engine of Ghostty.' },
  { title: 'Simulator.', text: 'iPhone and Android beside the chat, for you and your agent.' },
  { title: 'Scratchpad.', text: 'Notes of the project, always one glance away.' },
  { title: 'A cat.', text: 'It sleeps when your agent is done.' },
]
</script>

<template>
  <main class="wall">
    <section class="tile intro">
      <nav class="nav" aria-label="Website">
        <a :href="REPOSITORY">GitHub</a>
        <NuxtLink to="/account">Account</NuxtLink>
      </nav>
      <div class="hello">
        <span class="mark icon" aria-hidden="true" />
        <h1 class="title">
          Meet KrakenCode.
          <span>Build software you know and trust.</span>
        </h1>
        <div class="actions">
          <a v-if="installer" class="pill main" :href="installer">Download for {{ SYSTEMS[system!] }}</a>
          <a v-else class="pill main" href="#download">Download</a>
          <a class="pill" href="#how">How it works</a>
        </div>
        <p v-if="release" class="mono version">{{ release.version }} · macOS, Windows, Linux</p>
      </div>
    </section>

    <section class="tile sea">
      <HairlineFigure name="kraken" loops />
      <p class="say caption">
        <b>One arm for every agent.</b> Claude, Codex and the others you already use, in one window.
      </p>
    </section>

    <section class="tile why">
      <p class="say large">
        <b>Writing code is cheap now. Knowing your system is not.</b> You pour ideas into an agent, the app works, and a
        quiet fear stays: you don't know what you just built. KrakenCode gives you that back.
      </p>
      <img
        class="shot"
        src="/app.webp"
        width="2400"
        height="1500"
        alt="KrakenCode with a chat in which an agent adds Apple Pay to a shop, shows the file it edited and a chart of the tests."
      />
    </section>

    <section v-for="(step, i) in STEPS" :id="i === 0 ? 'how' : undefined" :key="step.figure" class="tile step">
      <HairlineFigure :name="step.figure" />
      <p class="say">
        <b>{{ step.title }}</b> {{ step.text }}
      </p>
    </section>

    <section class="tile desk" aria-label="What else is there">
      <ul>
        <li v-for="item in DESK" :key="item.title" class="say">
          <b>{{ item.title }}</b> {{ item.text }}
        </li>
      </ul>
    </section>

    <section class="tile glass">
      <HairlineFigure name="cloche" />
    </section>

    <section class="tile yours">
      <h2 class="say large"><b>What is yours stays inside.</b></h2>
      <ul class="facts">
        <li class="say"><b>Your login.</b> Agents run on your computer as you. KrakenCode never sees the login.</li>
        <li class="say"><b>Your keys.</b> They stay in the keychain of your system, never in a file.</li>
        <li class="say"><b>Your chats.</b> Plain files in your project. Git ignores them unless you say so.</li>
        <li class="say">
          <b>Our reports.</b> Crashes, speed and basic usage, never code. Turn them off, or read each one.
        </li>
      </ul>
      <NuxtLink class="pill" to="/account">See what we have about you</NuxtLink>
    </section>

    <section id="download" class="tile get">
      <div class="metal"><LiquidKraken /></div>
      <div class="installers">
        <h2 class="say large">
          <b>Release the kraken.</b> <template v-if="release">Version {{ release.version }}.</template>
        </h2>
        <ul v-if="release">
          <li v-for="one in downloads" :key="one.system">
            <span class="system">{{ one.system }}</span>
            <span class="note">{{ one.note }}</span>
            <span class="files">
              <a v-for="file in one.files" :key="file.name" class="pill" :href="file.href">{{ file.name }}</a>
            </span>
          </li>
        </ul>
        <p v-else class="say">
          The installers could not be listed now. They are all on
          <a class="link" :href="`${REPOSITORY}/releases/latest`">GitHub</a>.
        </p>
        <p class="say small">
          Apple has not notarized the Mac app yet. The first time, allow it in System Settings → Privacy &amp; Security
          → Open Anyway.
        </p>
      </div>
    </section>

    <footer class="tile foot">
      <span>KrakenCode by TheAlphaOnes</span>
      <nav aria-label="More">
        <a :href="REPOSITORY">Source</a>
        <a :href="`${REPOSITORY}/releases`">Releases</a>
        <a :href="`${REPOSITORY}/blob/master/LICENSE`">License</a>
        <NuxtLink to="/account">Your data</NuxtLink>
      </nav>
    </footer>
  </main>
</template>

<style scoped>
.intro {
  grid-column: span 2;
  display: flex;
  flex-direction: column;
  min-height: min(calc(100svh - 2 * var(--gap)), 860px);
  padding: 24px var(--pad) var(--pad);
}

.nav {
  display: flex;
  gap: 20px;
  color: var(--text-secondary);
  font-size: 14px;
}

.nav a:hover,
.foot a:hover {
  color: var(--text-primary);
}

.hello {
  display: grid;
  gap: 24px;
  margin-block: auto;
}

.icon {
  width: 84px;
}

.title {
  font-size: clamp(30px, 2.9vw, 44px);
  font-weight: 500;
  letter-spacing: -0.03em;
  line-height: 1.1;
  text-wrap: balance;
}

.title span {
  display: block;
  color: var(--text-secondary);
}

.actions {
  display: flex;
  flex-wrap: wrap;
  gap: 8px;
}

.version {
  color: var(--text-tertiary);
}

.sea {
  grid-column: span 4;
  display: flex;
  align-items: center;
  justify-content: center;
}

.sea .figure {
  /* Larger than its tile: only water is cut off. */
  flex: none;
  width: min(122%, calc((100svh - 40px) * 1.4));
  margin-block: -6%;
}

.caption {
  position: absolute;
  right: var(--pad);
  bottom: 28px;
  left: var(--pad);
  text-align: center;
  pointer-events: none;
}

.sea :deep(.read) {
  bottom: 12%;
  font-size: 14px;
}

.why {
  display: grid;
  justify-items: center;
  gap: var(--pad);
  padding: calc(var(--pad) * 1.6) var(--pad) 0;
}

.large {
  font-weight: 400;
  font-size: clamp(22px, 2.2vw, 32px);
  letter-spacing: -0.02em;
  line-height: 1.28;
}

.why .large {
  font-weight: 400;
  max-width: 30em;
}

/* Runs out at the bottom of its tile. */
.shot {
  width: min(100%, 1240px);
  height: auto;
  margin-bottom: -6%;
  border-radius: 12px 12px 0 0;
  box-shadow: 0 0 0 1px var(--border-strong);
}

.step {
  grid-column: span 2;
  display: grid;
  align-content: space-between;
  gap: 8px;
  padding: 20px var(--pad) var(--pad);
  scroll-margin-top: var(--gap);
}

.step .figure {
  width: auto;
  margin-inline: calc(var(--pad) * -0.75);
}

.desk {
  padding: calc(var(--pad) * 1.2) var(--pad);
}

.desk ul {
  display: grid;
  grid-template-columns: repeat(4, minmax(0, 1fr));
  gap: 32px 40px;
}

.glass {
  grid-column: span 3;
  display: grid;
  place-items: center;
  padding: 24px;
}

.glass .figure {
  max-width: 620px;
}

.yours {
  grid-column: span 3;
  display: grid;
  align-content: center;
  justify-items: start;
  gap: 28px;
  padding: var(--pad);
}

.facts {
  display: grid;
  grid-template-columns: repeat(2, minmax(0, 1fr));
  gap: 24px 32px;
}

.get {
  display: grid;
  grid-template-columns: repeat(2, minmax(0, 1fr));
  align-items: center;
  gap: var(--pad);
  padding: var(--pad);
}

.metal {
  justify-self: center;
  width: min(100%, 460px);
}

.installers {
  display: grid;
  gap: 24px;
}

.installers li {
  display: grid;
  grid-template-columns: 6em 1fr auto;
  align-items: center;
  gap: 12px;
  padding-block: 12px;
  border-top: 1px solid var(--border-default);
}

.system {
  font-weight: 500;
}

.note {
  color: var(--text-tertiary);
  font-size: 14px;
}

.files {
  display: flex;
  flex-wrap: wrap;
  gap: 6px;
}

.files .pill {
  height: 34px;
  padding-inline: 14px;
  font-size: 14px;
}

.small {
  font-size: 13px;
}

.foot {
  display: flex;
  flex-wrap: wrap;
  justify-content: space-between;
  gap: 12px 24px;
  padding: 24px var(--pad);
  color: var(--text-tertiary);
  font-size: 14px;
}

.foot nav {
  display: flex;
  flex-wrap: wrap;
  gap: 8px 20px;
}

@media (max-width: 1000px) {
  .intro,
  .sea,
  .step,
  .glass,
  .yours {
    grid-column: span 6;
  }

  .intro {
    min-height: 0;
    gap: 56px;
  }

  .sea {
    padding-bottom: 72px;
  }

  .sea .figure {
    width: 112%;
  }

  .step .figure {
    width: min(100%, 520px);
    margin-inline: auto;
  }

  .desk ul {
    grid-template-columns: repeat(2, minmax(0, 1fr));
  }

  .get {
    grid-template-columns: minmax(0, 1fr);
  }

  .metal {
    max-width: 300px;
  }
}

@media (max-width: 560px) {
  .desk ul,
  .facts {
    grid-template-columns: minmax(0, 1fr);
    gap: 18px;
  }

  .installers li {
    grid-template-columns: auto 1fr;
  }

  .files {
    grid-column: span 2;
  }
}
</style>
