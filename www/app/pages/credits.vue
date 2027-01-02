<script setup lang="ts">
import { EMAIL, LEGAL_DATE, REPOSITORY } from '../site'

const APP = [
  { name: 'Tauri', href: 'https://tauri.app', use: 'The window and the core', license: 'MIT or Apache 2.0' },
  { name: 'Ghostty', href: 'https://ghostty.org', use: 'The engine of the terminal', license: 'MIT' },
  { name: 'Vue', href: 'https://vuejs.org', use: 'The interface', license: 'MIT' },
  { name: 'CodeMirror', href: 'https://codemirror.net', use: 'The editor', license: 'MIT' },
  { name: 'Shiki', href: 'https://shiki.style', use: 'The colors of code', license: 'MIT' },
  { name: 'Tiptap', href: 'https://tiptap.dev', use: 'The message box and the scratchpad', license: 'MIT' },
  { name: 'OpenDraw', href: 'https://github.com/TheAlphaOnes/opendraw', use: 'Drawings', license: 'MIT' },
  {
    name: 'Eclipse Layout Kernel (elkjs)',
    href: 'https://github.com/kieler/elkjs',
    use: 'Arranges drawings',
    license: 'EPL 2.0',
  },
  { name: 'KaTeX', href: 'https://katex.org', use: 'Formulas', license: 'MIT' },
  { name: 'Reicon', href: 'https://github.com/dqev/reicon', use: 'Icons', license: 'MIT' },
  { name: 'Symbols', href: 'https://github.com/miguelsolorio/vscode-symbols', use: 'Icons of files', license: 'MIT' },
  { name: 'JetBrains Mono', href: 'https://www.jetbrains.com/lp/mono/', use: 'The font of code', license: 'OFL 1.1' },
  {
    name: 'oneko.js',
    href: 'https://github.com/adryd325/oneko.js',
    use: 'The cat, after the classic Neko',
    license: 'MIT',
  },
]
const SITE = [
  {
    name: 'Hairline',
    href: 'https://github.com/lucasmarkes/hairline',
    use: 'The engine of the line figures',
    license: 'MIT',
  },
  {
    name: 'Paper Shaders',
    href: 'https://github.com/paper-design/shaders',
    use: 'The liquid metal',
    license: 'Apache 2.0',
  },
  { name: 'Nuxt', href: 'https://nuxt.com', use: 'The website', license: 'MIT' },
  { name: 'Better Auth', href: 'https://better-auth.com', use: 'Signing in', license: 'MIT' },
  { name: 'Drizzle', href: 'https://orm.drizzle.team', use: 'The database', license: 'Apache 2.0' },
]
</script>

<template>
  <PaperPage
    title="Credits"
    intro="KrakenCode stands on the work of many others. Thank you."
    group="legal"
    figure="ledger"
    :date="LEGAL_DATE"
  >
    <h2>In the app</h2>
    <div class="table">
      <table>
        <thead>
          <tr>
            <th>What</th>
            <th>For</th>
            <th>License</th>
          </tr>
        </thead>
        <tbody>
          <tr v-for="one in APP" :key="one.name">
            <th>
              <a :href="one.href">{{ one.name }}</a>
            </th>
            <td>{{ one.use }}</td>
            <td>{{ one.license }}</td>
          </tr>
        </tbody>
      </table>
    </div>

    <h2>On this website</h2>
    <div class="table">
      <table>
        <thead>
          <tr>
            <th>What</th>
            <th>For</th>
            <th>License</th>
          </tr>
        </thead>
        <tbody>
          <tr v-for="one in SITE" :key="one.name">
            <th>
              <a :href="one.href">{{ one.name }}</a>
            </th>
            <td>{{ one.use }}</td>
            <td>{{ one.license }}</td>
          </tr>
        </tbody>
      </table>
    </div>

    <h2>And all the others</h2>
    <p>
      These are the ones you see most. Every library that we use is listed in the package files of the
      <a :href="REPOSITORY">source</a>, each under its own license. Is something missing or wrong here? Write to
      <a :href="`mailto:${EMAIL}`">{{ EMAIL }}</a>.
    </p>
  </PaperPage>
</template>
