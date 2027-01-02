<script setup lang="ts">
import { EMAIL, LEGAL_DATE, REPOSITORY, TAOHQ } from '../site'
</script>

<template>
  <PaperPage
    title="Terms"
    intro="The rules for using KrakenCode and this website, in words you can read."
    group="legal"
    figure="balance"
    :date="LEGAL_DATE"
  >
    <h2>The agreement</h2>
    <p>
      By using KrakenCode, this website or an account here, you accept these terms. If you don't, please don't use them.
      KrakenCode is made by <a :href="TAOHQ">taohq</a> in India.
    </p>

    <h2>What you may do</h2>
    <p>
      You may install the builds that we publish and use them for yourself. You may also read the source, change it for
      your own use, and send changes back.
    </p>
    <p>
      The <a :href="`${REPOSITORY}/blob/master/LICENSE`">license</a> has the exact rules for the app and its source.
      Where it and this page differ, the license counts.
    </p>

    <h2>What needs our permission first</h2>
    <ul>
      <li>Using KrakenCode, or a changed version of it, for commercial purposes.</li>
      <li>Selling it, or charging for access to it.</li>
      <li>Giving builds of it to others, or publishing it under another name.</li>
    </ul>
    <p>
      Write to <a :href="`mailto:${EMAIL}`">{{ EMAIL }}</a> to ask.
    </p>

    <h2>What is yours stays yours</h2>
    <p>We claim nothing of your projects, your code, your prompts, or what your agents make for you.</p>

    <h2>Agents act for you</h2>
    <p>
      KrakenCode starts programs of other companies on your computer, with your login. They can change and delete files,
      run commands, and spend money on your plan. They can also be wrong.
    </p>
    <ul>
      <li>You choose what an agent may do without asking, and you answer for what it does.</li>
      <li>Keep a backup or a commit before you let one change a project.</li>
      <li>Read what it made before you ship it.</li>
      <li>The terms of each agent's maker apply to it, as do their prices and limits.</li>
    </ul>

    <h2>Play fair</h2>
    <p>
      Don't use KrakenCode or this website to break the law, to attack others, to get around the limits or the security
      of a service, or to overload our servers. We can close an account that does.
    </p>

    <h2>Your account</h2>
    <p>
      You don't need one. If you have one, keep your Google login safe. You can delete the account at any time on the
      <NuxtLink to="/account">account page</NuxtLink>.
    </p>

    <h2>Names of others</h2>
    <p>
      Claude, Codex, OpenCode, Antigravity, Cursor, Grok, Sarvam, GitHub, Apple, Android and other names belong to their
      owners. KrakenCode works with them, and is not made or endorsed by them.
    </p>

    <h2>No warranty</h2>
    <p>
      KrakenCode is young, and it is provided as it is, without a warranty of any kind. As far as the law allows, we are
      not liable for damage that comes from using it, such as lost data, lost work or costs of an agent. Rights that the
      law gives you and that can't be waived stay.
    </p>

    <h2>Changes, and the law</h2>
    <p>
      We can change these terms, and the date at the top then changes too. If you go on using KrakenCode after that, the
      new ones apply. The laws of India apply, together with the consumer rules of your own country that can't be
      waived.
    </p>
  </PaperPage>
</template>
