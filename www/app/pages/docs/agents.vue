<template>
  <PaperPage
    title="Agents"
    intro="Use the agents you already pay for, several at once, and stay the one who decides."
    group="docs"
    figure="kraken"
  >
    <h2>Which ones work</h2>
    <p>
      Claude, Codex, OpenCode, Antigravity, Cursor, Grok Build and Sarvam Code. You can also add any agent that speaks
      the <a href="https://agentclientprotocol.com">Agent Client Protocol</a>, from a public list or with your own
      command.
    </p>

    <h2>Model, effort and permissions</h2>
    <p>
      They stand under the message box, and each chat has its own. The permissions say what the agent may do without
      asking. The choices come from the agent itself, so they differ from one to another. When it needs more, it asks
      you in the chat.
    </p>

    <h2>Correct it while it works</h2>
    <p>
      Just write. Claude, Codex and Antigravity read your message in the middle of their reply. For the others it waits
      its turn. <kbd>Esc</kbd> stops a reply.
    </p>

    <h2>Many at once</h2>
    <p>
      Each chat can work in the folder of the project, or in a worktree of its own. A worktree is a second copy on its
      own branch, so agents in different ones never change each other's files. Choose what new chats get in
      <b>Settings → Chats → New chats work in</b>.
    </p>

    <h2>Subagents</h2>
    <p>
      An agent can give parts of its work to others, also to an agent of another maker. They are listed under their
      chat. Open one to read along, write to it, or stop it.
    </p>

    <h2>Useful commands</h2>
    <div class="table">
      <table>
        <tbody>
          <tr>
            <th><code>/btw</code></th>
            <td>Ask on the side. It knows the chat, and does not disturb it.</td>
          </tr>
          <tr>
            <th><code>/resume</code></th>
            <td>Go on with an earlier session of an agent, also one from the terminal.</td>
          </tr>
          <tr>
            <th><code>/rename</code></th>
            <td>Name the chat after what it is about now.</td>
          </tr>
          <tr>
            <th><code>/subagents</code></th>
            <td>See, stop and clear the subagents of the chat.</td>
          </tr>
          <tr>
            <th><code>/auto-continue</code></th>
            <td>Go on by itself when your limit starts again.</td>
          </tr>
          <tr>
            <th><code>/when-idle</code></th>
            <td>Let the agent decide what to do when the chat is idle.</td>
          </tr>
        </tbody>
      </table>
    </div>
    <p>The commands of the agent itself are in the same list.</p>

    <h2>Limits</h2>
    <p>
      The ring beside the message box shows how full the memory of the chat is, and for some agents how much of your
      plan is used. <b>Usage</b> counts the tokens per day, agent and model.
    </p>
  </PaperPage>
</template>
