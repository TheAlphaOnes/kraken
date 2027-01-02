<template>
  <PaperPage title="Toolbox" intro="Set something up once, and every agent has it." group="docs" figure="drawers">
    <h2>Skills</h2>
    <p>
      A skill tells agents how to do one thing well. Find them in <b>Toolbox → Skills</b>, from the catalog of
      skills.sh, and add one to a project with a click. A profile adds several together. In a chat, name one with
      <kbd>$</kbd>.
    </p>
    <p>A skill is text that an agent follows. Read the ones from people you don't know.</p>

    <h2>Instructions</h2>
    <p>
      What every agent should know about your project, in <code>AGENTS.md</code>. KrakenCode makes a
      <code>CLAUDE.md</code> that points to it, so there is only one text to keep up to date. You can save your own as
      templates.
    </p>

    <h2>Tool servers (MCP)</h2>
    <p>
      Add a server with its command or its address, or import those that your agents have already. The keys go into the
      keychain of your system. Each agent still asks before it uses a tool, as its permissions say.
    </p>

    <h2>A browser for agents</h2>
    <p>
      With the program <code>agent-browser</code>, an agent opens your app in a browser and tries it, and you watch in
      <b>Web</b>. Turn it on under <b>Toolbox → Servers</b>.
    </p>

    <h2>Simulator</h2>
    <p>
      An iPhone simulator of Xcode or an Android emulator, beside your chat. You can use it, and so can your agent: it
      taps, types and looks at the screen. You need Xcode on a Mac, or the Android SDK.
    </p>

    <h2>Voice</h2>
    <p>
      Speak your message instead of typing it. This uses Sarvam, with a key of your own that you enter in
      <b>Settings → Voice</b>.
    </p>
  </PaperPage>
</template>
