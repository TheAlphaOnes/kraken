<template>
  <PaperPage
    title="Get started"
    intro="From the download to your first change that you understand."
    group="docs"
    figure="kraken"
  >
    <h2>1. Install KrakenCode</h2>
    <p>
      Get the installer for your system from the <NuxtLink to="/#download">download section</NuxtLink>. There are builds
      for Macs with Apple silicon, and for Windows and Linux on x64.
    </p>
    <p>
      Apple has not notarized the Mac app yet. If macOS does not open it the first time, go to
      <b>System Settings → Privacy &amp; Security</b> and choose <b>Open Anyway</b>.
    </p>

    <h2>2. Bring an agent</h2>
    <p>
      KrakenCode runs the coding agents that you already have, with your own login and plan. It sells no models. If you
      have none yet, the app writes the install command of its maker into a terminal, and you press Enter. See
      <NuxtLink to="/docs/agents">Agents</NuxtLink>.
    </p>

    <h2>3. Open a project</h2>
    <p>
      A project is a folder on your computer. Open one, clone a repository, or create an empty project. You can also
      start a chat without a project.
    </p>
    <p>
      Before an agent starts in a folder, KrakenCode asks if you trust it. Agents read what is in there and can run it,
      so say yes only if you know where the files come from.
    </p>

    <h2>4. Ask for something small</h2>
    <p>Write what you want, and press Enter. While you write:</p>
    <ul>
      <li><kbd>@</kbd> brings in a file, a drawing, an issue or another chat.</li>
      <li><kbd>$</kbd> brings in a skill.</li>
      <li><kbd>/</kbd> lists the commands.</li>
    </ul>

    <h2>5. Look at what changed</h2>
    <p>
      Open <b>Changes</b>. Read the lines, comment on the ones you don't like, and commit what you understood. That is
      the whole idea: <NuxtLink to="/docs/design">design it</NuxtLink>, let agents build it, and
      <NuxtLink to="/docs/changes">know it</NuxtLink>.
    </p>

    <h2>Do I need an account?</h2>
    <p>
      No. Everything works without one. If you sign in, we know who uses KrakenCode, and you can see
      <NuxtLink to="/account">all that we have about you</NuxtLink>.
    </p>
  </PaperPage>
</template>
