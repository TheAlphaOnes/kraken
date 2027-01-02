<template>
  <PaperPage
    title="Design"
    intro="Work out the system first, in the same place where it gets built."
    group="docs"
    figure="plan"
  >
    <h2>Graph</h2>
    <p>
      Draw your architecture in <b>Graph</b>. Each drawing is a file in <code>.kraken/drawings</code>, so you can commit
      it, and agents can read and change it. You see their changes as they happen.
    </p>

    <h2>Drawing and building together</h2>
    <p>
      Name a drawing in a message with <kbd>@</kbd>, and the agent works from it. Or ask for one: “Draw how the checkout
      works now.”
    </p>
    <p>
      With <b>Draw the architecture first</b> in the settings, agents plan a change in the drawing “Architecture” before
      they build it, and bring the drawing in line with the code at the end.
    </p>

    <h2>Scratchpad</h2>
    <p>
      Notes of the project, in the sidebar on the right, whichever view you are in. It takes headings, lists, tasks,
      tables and pictures. Agents can read it, and add to its end when you ask for that.
    </p>

    <h2>The sidebar on the right</h2>
    <p>
      Put things beside your chat: a drawing, the changes, a file, a terminal, a web page, a simulator, or another chat.
      Press <kbd>⌘J</kbd>, or <kbd>Ctrl+Shift+J</kbd> on Windows and Linux, to find or open one.
    </p>

    <h2>What is in .kraken</h2>
    <div class="table">
      <table>
        <tbody>
          <tr>
            <th><code>drawings/</code></th>
            <td>Your drawings. Commit them if you like.</td>
          </tr>
          <tr>
            <th><code>skills/</code></th>
            <td>Skills of the project, offered to every agent.</td>
          </tr>
          <tr>
            <th><code>chats/</code></th>
            <td>Your chats. Git ignores them.</td>
          </tr>
          <tr>
            <th><code>notes/</code></th>
            <td>The scratchpad. Git ignores it.</td>
          </tr>
        </tbody>
      </table>
    </div>
  </PaperPage>
</template>
