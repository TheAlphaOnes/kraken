<template>
  <PaperPage
    title="Changes and Git"
    intro="See what changed, line by line, and commit only what you understood."
    group="docs"
    figure="sheets"
  >
    <h2>Read it</h2>
    <p>
      <b>Changes</b> shows what differs from the last commit. You can also compare with the place where your branch
      began, or look at one of the last commits.
    </p>

    <h2>Send it back</h2>
    <p>
      Comment on a line. The comment goes into the message box of your chat, and you send it when you are done with all
      of them.
    </p>

    <h2>Commit it</h2>
    <p>
      Choose whole files, or single parts of a file, and commit or discard only those. The agent of your chat can write
      the message. Your hooks run as always.
    </p>

    <h2>Push and pull</h2>
    <p>
      One button offers what comes next: commit, push, pull, or open a pull request. A push never overwrites, and
      pushing to the main branch asks first. When a merge or a rebase stops, finish it there, cancel it, or give the
      files with a conflict to the agent.
    </p>

    <h2>Undo an agent</h2>
    <p>
      Edit an earlier message, and the chat goes back to it. You can undo the files that changed since then, too. Files
      that someone else may have changed stay, unless you choose them.
    </p>

    <h2>GitHub</h2>
    <p>
      Pull requests, issues, checks and the runs of Actions are in the app. This needs GitHub's own program
      <a href="https://cli.github.com"><code>gh</code></a
      >, signed in. KrakenCode never sees its token. Open a pull request in a chat and it gets a worktree of its own.
      When a check fails, one click puts what failed into the message box.
    </p>
  </PaperPage>
</template>
