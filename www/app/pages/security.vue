<script setup lang="ts">
import { EMAIL, LEGAL_DATE, REPOSITORY } from '../site'
</script>

<template>
  <PaperPage
    title="Security"
    intro="How KrakenCode keeps agents in check, and how to tell us about a hole."
    group="legal"
    figure="dock"
    :date="LEGAL_DATE"
  >
    <h2>Report a problem</h2>
    <p>
      Found a way around something on this page? Write to
      <a :href="`mailto:${EMAIL}?subject=Security`">{{ EMAIL }}</a> with the subject “Security”, and please not in a
      public issue. Say what you did, what happened, and which version you have. Give us time to fix it before you
      publish it.
    </p>
    <p>
      Test only on your own computer and your own account. There is no paid bounty, but we gladly thank you in the
      release notes.
    </p>

    <h2>What guards you in the app</h2>
    <ul>
      <li>
        <b>Trust first.</b> A folder can name programs that start together with an agent. So no agent starts in a folder
        before you say that you trust it.
      </li>
      <li><b>Permissions.</b> Each chat has its own mode for what its agent may do without asking.</li>
      <li>
        <b>Your logins.</b> Agents run with the login that you gave them yourself. KrakenCode never sees or stores it.
        GitHub works through your own <code>gh</code>.
      </li>
      <li><b>Keys</b> of your tool servers and of voice are in the keychain of your system, not in a file.</li>
      <li><b>Pages</b> that an agent makes for a chat run sealed off, without your files or the network.</li>
      <li>
        <b>Git.</b> The buttons of KrakenCode never push by force. An agent with permission to run commands can still do
        anything that you can.
      </li>
    </ul>

    <h2>Get the real one</h2>
    <p>
      We publish installers only as <a :href="`${REPOSITORY}/releases`">releases on GitHub</a>, and the buttons on this
      website lead there. Apple has not notarized the Mac app yet, so macOS asks you to confirm it the first time.
    </p>

    <h2>Updates</h2>
    <p>Fixes come with the newest version only. The app tells you when there is one.</p>
  </PaperPage>
</template>
