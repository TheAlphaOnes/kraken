<script setup lang="ts">
import { EMAIL, REPOSITORY } from '../../site'
</script>

<template>
  <PaperPage title="Help" intro="When something does not work, and where to tell us." group="docs" figure="dock">
    <h2>macOS does not open the app</h2>
    <p>
      Apple has not notarized it yet. Try to open it once, then go to
      <b>System Settings → Privacy &amp; Security</b> and choose <b>Open Anyway</b>. Use only the installer from our
      <a :href="`${REPOSITORY}/releases/latest`">releases</a>.
    </p>

    <h2>An agent is missing or not signed in</h2>
    <p>
      Look in <b>Settings → Agents</b>. You sign in with the program of the agent itself, in a terminal. If it works in
      your terminal but not in KrakenCode, restart KrakenCode.
    </p>

    <h2>GitHub shows nothing</h2>
    <p>
      Install <a href="https://cli.github.com"><code>gh</code></a> and run <code>gh auth login</code> in a terminal.
    </p>

    <h2>No notifications</h2>
    <p>
      They come only while another app is in front. Send a test in <b>Settings → Notifications</b>, allow KrakenCode in
      the settings of your system, and check that no Focus is on.
    </p>

    <h2>The app is slow</h2>
    <p>
      Open <b>Usage → Performance</b>. It shows what each agent and the app need now, and when the window froze. “Copy
      report” there makes a text for an issue, without the names of chats or projects.
    </p>

    <h2>How do I update?</h2>
    <p>
      The app shows “Update” at the bottom when there is a new version. You download the installer and run it. Your
      chats and settings stay.
    </p>

    <h2>Where are my chats?</h2>
    <p>
      In <code>.kraken/chats</code> in each project, as plain files. Delete one in the left sidebar, or find older ones
      in <b>Archive</b>.
    </p>

    <h2>Make your own theme</h2>
    <p>
      Go to <b>Settings → Appearance → New theme</b>, or write one as a file:
      <a :href="`${REPOSITORY}/blob/master/docs/themes.md`">how a theme file looks</a>.
    </p>

    <h2>Still stuck?</h2>
    <p>
      Open an <a :href="`${REPOSITORY}/issues`">issue on GitHub</a>, with your version from the bottom of the settings.
      Issues are public, so leave out code and keys. For anything private, write to
      <a :href="`mailto:${EMAIL}`">{{ EMAIL }}</a>. For a security hole, see
      <NuxtLink to="/security">Security</NuxtLink>.
    </p>
  </PaperPage>
</template>
