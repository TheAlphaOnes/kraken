# KrakenCode

Desktop app: Tauri 2 (Rust, edition 2024), Vue 3.5, TypeScript, Vite. Package manager: pnpm.

## Commands

- `scripts/build-ghostty-vt.sh`: build the terminal engine. Once per machine, before the first Rust build
- `pnpm tauri dev`: run the desktop app (Vite on port 1420, fixed)
- `pnpm build`: type-check and build the frontend
- `cargo check --manifest-path src-tauri/Cargo.toml`: check the Rust code
- `cargo test --manifest-path src-tauri/Cargo.toml`: test the project files, the agents, and the terminal's input, images and text search. Add `-- --ignored` to also start the installed agents, without a prompt. `KRAKEN_AGENT` in `session.rs` asks a real model

## Parts

- **State**: Pinia. Each feature keeps its shared state in `<name>-store.ts`. The settings are in `src/lib/settings.ts`.
- **Views** fill the center: Agent, Editor, Changes, Graph, Terminal, GitHub, Toolbox, Usage, Settings (`src/app/views.ts`).
- **Left sidebar** (`src/app/ProjectList.vue`): the projects, the chats inside each one, and the buttons of the app at the bottom. Put nothing else there.
- **Projects**: a project is a folder. Chats, drawings, terminals, open files and notes belong to one project. Every command names its project by path, and Rust refuses a path that the user did not choose in the folder dialog. `src/features/project/project-store.ts` has the list and the open one.
- **Cloning** (`src-tauri/src/project/clone.rs`, `CloneRepository.vue`, `clone-store.ts`): a clone runs in the background and reports its stage, percent and speed through `clone-changed`. It can be cancelled (the process group ends and the partial folder goes) or retried, and the left sidebar keeps it in view after the page closes.
- **Trust** (`src-tauri/src/project/trust.rs`, `TrustQuestion.vue` in the chat): an agent also starts what its folder names, such as the servers in `.mcp.json`. So Rust starts none in a folder before the user trusts it (`trusted_root`), and asks what is not about the project elsewhere (`nowhere`). A worktree follows its project, but one with a pull request is asked for.
- **`.kraken`** (`src-tauri/src/project/kraken.rs`, `src/features/project/kraken-api.ts`): a folder in the project, made at the first save. `chats/` and `notes/` are private (its `.gitignore`), `drawings/` can be committed, `skills/<name>/SKILL.md` are offered to every agent after `$`, and so are those in `.agents/skills` that the agent does not tell itself.
- **Project files** (`src/features/project/`): the file tree, in the right sidebar of the Editor. Rust reads and writes them, and refuses paths outside the project (`src-tauri/src/project/`).
- **Right sidebar**: what belongs to the current view. A view with nothing for it gets its place (`isOwnView`). Agent: the scratchpad (`src/features/scratchpad/`), one per project. Editor: the file tree. Changes: the changed files. Graph and Terminal: the open sessions, with `src/ui/SessionList.vue`.
- **Editor** (`src/features/editor/`): CodeMirror 6. `open-files-store.ts` owns the open files, shown as tabs above the bottom bar, and keeps unsaved changes between launches. `language-of.ts` picks the language of a file: CodeMirror's, or Shiki's colors where it has none. `completion.ts` suggests names from the open files.
- **Media** (`MediaPage.vue` in the editor, `src-tauri/src/project/media.rs`): pictures, films and sounds of the project open in a tab. Rust sends them in parts at an address of its own (`kraken-media`), and only the endings that it lists.
- **Search** (`FindPanel.vue` in the editor, `ProjectSearch.vue` in the project, `search.rs`): find and replace in the open file, and text in all files in the place of the file tree. CodeMirror and Rust do the work, the panels are ours. `target` in `open-files-store.ts` is the place that a file opens at.
- **Markdown** (`src/ui/markdown/`): one renderer for the chat and for files. It makes Vue nodes and never HTML. `renderPage` is for files (`MarkdownPage.vue`): links, pictures and tasks of the project, and a few harmless tags of raw HTML. Pictures of the web are links.
- **Changes** (`src/features/changes/`): what is not as in the last commit, with comments on lines that go to the message box of the open chat. `src-tauri/src/project/git.rs` runs the user's Git on a copy of the index, so that it never changes what is staged.
- **What the changes are compared with** (`ScopePicker.vue`, `Scope` in `git.rs`): the last commit, the place where the branch left the main one, or one of the last commits. Only the first can be committed.
- **Commits** (`src/features/git/`, `src-tauri/src/project/publish.rs`): only the chosen files, at the user's click. What writes to the history lives there and not in `git.rs`, and runs the hooks in the user's own environment. `agents/writer.rs` lets the agent of the chat write the message: one question to a small model (`one_shot` in the driver), without tools and without a session.
- **Push and pull** (`remote.rs`, `sync-store.ts`, `next-step.ts`): a push never overwrites, a pull only goes forward, and the quiet look at the server never asks for a password. `next-step.ts` decides what the one button in the changes does, and why something cannot be done. A push to the main branch asks first.
- **Unfinished work** (`unfinished.rs`, `UnfinishedStep.vue`): a merge or a rebase that stopped is finished or cancelled in the changes, or the agent gets the files with a conflict. `join.rs` and `JoinStep.vue` bring both sides together when each has new commits. Nothing is ever pushed by force.
- **Parts of a file** (`parts.rs`): some hunks of a file can be committed or discarded. The page sends the patch that the user saw, and Rust refuses when the file has another one by now. The commit uses an index of its own, so that hooks run and what is staged stays.
- **Pull request of the branch** (`github.rs`, `github-store.ts`, `PullRequestChip.vue`): only through the user's own `gh`, so the app never sees a token. A missing program or login becomes a command in a new terminal. The pull request stands next to the branch. Failed checks and comments go to the message box, and the user sends them. A `#` in the branch menu opens a pull request in a chat with a worktree. Tests use a script in place of `gh`, never a real repository.
- **Worktrees and branches** (`WorkspaceRow.vue`, `BranchPicker.vue` in the chat, `git-store.ts` in the project): a chat works in the folder of its project or in a worktree of its own, which its first message makes in the data folder of the app. `folder` in `project-store.ts` is that place, for the files, the terminals and the changes. `openPath` stays the project, for `.kraken`. The worktree goes with its chat, unless it has changes that are not committed. `worktrees.rs` makes them, `WorktreesPage.vue` lists them all. What a new one gets (files that Git ignores, and a command) is in `worktrees.json` in the config folder. The command runs in a terminal with `KRAKEN_PROJECT_ROOT` and `KRAKEN_WORKTREE_PATH`, but never by itself where somebody else can have written the branch (`hold_command`).
- **File icons** (`src/ui/file-icons/`): the Symbols pack in softer colors, in `symbols.json`. Every other icon is from reicon.
- **Themes** (`src/features/themes/`): Kraken, Black, those in `theme-file.ts` (such as Sage and Ember), and the user's own, made in the settings or loaded from a file, see `docs/themes.md`.
- **Chat** (`src/features/chat/`): Claude, Codex, OpenCode, Antigravity, Cursor, Grok Build, Sarvam Code or an agent that the user added answers. `agents/agent.ts` is what the chat needs from each, `agents/index.ts` lists those of the app, `agents/agents-store.ts` has all. Each chat keeps its own agent, model, effort and permission mode (`Setup` in `agents/agents-store.ts`, saved in the chat file). The modes and the `/` commands are the agent's own, from its driver. `$` offers the skills of the agent. Subagents are listed under their chat in the left sidebar. `AgentLogo.vue` has the logos, and an icon for the added ones. The user keeps the agents that they use (`kept` in the store), and only those show. `AddAgent.vue` is the page to add one, opened from the settings and the model picker. Install writes the maker's command (`install_command` in the driver) in a new terminal, and the user runs it.
- **Editing an earlier message** (`EditingNote.vue`, `sendInstead` in `chats-store.ts`): the message goes back to the message box, what came after it goes, and the agent starts a new session with what stays. Each reply keeps snapshots of Git from before and after it (`ChangedFiles`), so its file changes can be undone, also alone (`FilesChanged.vue`).
- **Long chats** (`use-shown-messages.ts`, `FindInChat.vue`): only the last messages are in the page, the earlier ones come when the user scrolls up, and the work of an agent is made when it is opened. The search shows all of them first. A file that an agent names opens in the editor (`local-links.ts`). `MessageMarks.vue` has a line for each message of the user at the left edge, with a preview, and a click goes there.
- **Search in chats** (`ProjectList.vue`, `search_chats` in `project/search.rs`): the search of the left sidebar also looks in the messages of all chats, but not in the work of an agent. Rust reads the files, and tells the last place in each. A click opens the chat there, with `FindInChat.vue` (`wanted` in `chats-store.ts`).
- **Waiting messages** (`queue` in `chats-store.ts`, `WaitingMessages.vue`): what the user sends while an agent works. Each one goes out when the reply before it is done, and none after a stop or a failure. "Send now" gives a message to Claude, Codex and Antigravity in the middle of the reply (`steer` in `protocol.rs`, `KRAKEN_STEER` in `session.rs`): it stays in the list until `Event::Steered` tells that it was read, and the reply goes on in a new part below it. All others stop first, also OpenCode, which refuses a second prompt. While a reply only waits for its subagents (`Event::Resting`), a message goes out at once.
- **Questions** (`QuestionCard.vue`, `Asked` in `protocol.rs`): Claude waits for the answer in its tool. Codex asks at the end of its turn, and the answer starts the next turn of the same reply.
- **Notifications** (`src/lib/notify.ts`, `src-tauri/src/notify.rs`): when an agent is done or needs an answer, each with its own setting. Rust shows them only while another app is in front. A click opens the chat (macOS), and the icon of the app has the number of chats that wait. A development build sends them in the name of Terminal. A Focus of the system mutes them. A reply that ended unseen marks its chat (`unseen` in `chats-store.ts`), until the user looks at it (`seenId`, which `App.vue` tells).
- **GitHub** (`src/features/github/`, `Item` in `github.rs`): the pull requests and the issues of all projects, each with a page of its own: the text, the checks, the comments. `begin-chat.ts` makes a chat with a first message in its box, and never sends it. A pull request gets a worktree. A comment goes to GitHub at the click of the user.
- **Chat files** (`chat-file.ts`, `chats-store.ts`): one `.jsonl` per chat. The file names the session of the agent (`session`), so that the chat goes on in it after a restart. Another agent, or one that lost it, gets the earlier messages as text. `branch` in the store copies a chat, whole or up to one message, and the copy is independent. A message can answer words of the agent (`replyTo`).
- **Unsent messages** (`composer/draft-store.ts`): the text, the files and the quote in the message box of each chat, kept in IndexedDB, so they survive a restart. A chat without a message has no file, so a new chat of its project takes its place and its text.
- **Agents** (`src-tauri/src/agents/`): runs the programs of the agents that the user installed, with the user's own login. KrakenCode never sees or stores a login. They ask before they edit or run something. `protocol.rs` is the contract, each agent is one file, `driver.rs` lists them. A new agent is one file and one entry there, and one entry in `agents/index.ts`.
- **Earlier sessions** (`past.rs`, `EarlierSessions.vue`, `recall.ts`): what an agent did in the folder before, also in a terminal, can go on as a chat, with `/resume` or from the menu of a project. `past` in the driver lists the sessions and `recall` reads one, both without a prompt. Never remove a session that the app did not make: `leave` in `acp.rs` is only for its own.
- **ACP** (`src-tauri/src/agents/acp.rs`): the Agent Client Protocol, version 1. All but Claude and Codex use it, and only say where they differ (`Dialect`). Every agent that the user added uses it as it is. A reply can go on after the prompt is answered, while subagents work.
- **Subagents outlive a stop**: neither a stop nor a message ends them. `finish` in each protocol keeps those that go on, and `later` in `agent.ts` brings what they do between two replies to the message that started them. Each one can be stopped alone (`stop_subagent`), except in Sarvam Code and Antigravity. Those two also end their subagents when a running turn is cancelled, and so may any agent that does not say otherwise (`subagents_outlive_cancel`). `KRAKEN_STOP` in `session.rs` tries it with a real agent.
- **What a subagent works with** (`Event::SubagentSetup`): the model and the effort that really work, never a guess. `child_files.rs` follows the subagents of Sarvam Code and Antigravity in the files that they write, because their protocol only tells that one was started.
- **Background tasks** (`agents/tasks/`, `BackgroundTasks.vue` in the chat): what outlived the call that started it, such as a server, listed per chat above the message box. Claude and Codex tell about theirs (`Told` in `tasks/mod.rs`). For every agent, a look at the processes finds the rest: only those that a command began, by parent or by a mark in the environment (`KRAKEN_SESSION_MARK`). It shows too little rather than noise, and looks only while there is something to see. Rust decides what to stop, checks the start time of a process first, and never signals the group of the agent. They end with their chat and with the app. In the terminal view (`task-terminals-store.ts`) each one opens in a terminal without a shell, which `terminal/follow.rs` fills from its output and which stays after the task has ended. Closing it stops nothing. What a task prints comes from the agent (Codex), from the file that the result of the call names (Claude, OpenCode), or from where the agent keeps it (`task_logs` in the driver, `tasks/logs.rs`). Try a change with a real turn of each agent: `KRAKEN_STAY` in `session.rs`.
- **Replies that nobody asked for** (`Event::Woke`, `goOn` in `agent.ts`): Claude works again when a background task ends. Codex does not, so `wake_up` in `codex.rs` starts a turn when the last subagent that outlived a stop is done. That is a reply of its own in the chat. When a message was sent at the same moment, both are one reply.
- **Subagents from other agents** (`team.rs`, `tool_server.rs`, `bridge.rs`): the agent of a chat can give work to the other agents that the user keeps, with tools of an MCP server in the app. The agent starts KrakenCode once more as a bridge to it (`main.rs`), with a token for its session. They go on after the reply and end with the chat, ask the user in the chat, never may do more than the chat, and can start none themselves.
- **Tool servers** (`src/features/toolbox/servers/`, `src-tauri/src/servers/`): the MCP servers of the user, set up once for all agents. `servers.json` in the config folder has what each one runs, and a dialog of the system asks before that changes. The values, such as keys, are only in the keychain (`vault.rs`), never in a file, an argument, a log or an answer to the page. An agent gets each server under its own name as a bridge (`bridge.rs`) with a token for that session and that server, and `relay.rs` runs the server here: a command, or streamable HTTP with `curl` (`address.rs`). So its tools ask as always; only those of the server `krakencode` do not. A name that the agent has in its own settings is left out (`found.rs`, which also imports and never writes there), and Claude gets none when a company manages its servers. `read-server.ts` reads what instructions show. `sign_in.rs` signs in with OAuth.
- **Browser for agents** (`servers/browser.rs`, `BrowserPreview.vue`, `BrowserPage.vue` in the chat): the `agent-browser` program, which the user installs, as a tool server that is always in the list and off at first. Rust alone says what it runs. Each chat has a session of its own, shared with the agents that work for it, and it closes with the chat. `Event::Browser` tells the port of its live picture once an agent used it. The page shows it and sends the mouse and the keys of the user (`browser-screen.ts`). `BrowserSettings.vue` has its settings, kept in `browser.json`. Do not build a browser of our own.
- **Accounts** (`accounts.rs`, `AccountForm.vue`): another account of the user for Claude or Codex is an agent with the id `claude@work` and a folder of its own (`CLAUDE_CONFIG_DIR`, `CODEX_HOME`). The makers forbid to share a login and to get around a limit. So the user alone chooses the account, the app never changes it or suggests to, no login is read or copied, and an account never works for another chat (`others_of`).
- **Added agents** (`added.rs`, `registry.rs`): from the public list of ACP agents, or a command that the user enters. Rust keeps what each one runs in `agents.json` in the config folder, and asks in a dialog of the system before it adds one. The page only sends its id.
- **Toolbox** (`src/features/toolbox/`): what the user gives to every agent. Two tabs that share nothing, also not a search: `skills/` and `servers/` (MCP).
- **Skills** (`src/features/toolbox/skills/`, `src-tauri/src/skills/`): what the project has, the favorites, and skills.sh. `catalog.rs` asks the site, `repository.rs` gets the files from GitHub at one commit and keeps them in the cache, `installed.rs` puts them into the project, `lock.rs` writes `skills-lock.json` as the `skills` program does. A skill is always real files in `.agents/skills` and `.claude/skills`, never links, and is one skill for the user. The first add goes through its page, and a favorite with the same hash needs one click. Nothing of a skill ever runs, each audit stays apart, and what would be lost is asked about first. `web.rs` is the `curl` that this and the list of agents share.
- **Usage** (`src/features/usage/`): the tokens of all agents, per day, agent and model. `src-tauri/src/agents/history.rs` counts them from the history that each agent keeps on the computer, also of work outside the app. It takes only the counts.
- **Limits and context**: an agent tells the limits of the user's plan without a prompt (`limits` in `driver.rs`), and what changed while it answers (`Event::Limits`, `Event::Context`). `agents/limits-store.ts` keeps the limits, `composer/ContextRing.vue` shows both. Neither uses the user's login.
- **Saving at the end** (`src/lib/leaving.ts`, `src-tauri/src/leaving.rs`): what saves with a delay registers with `beforeLeaving`. The app waits for it before it quits.
- **Terminal**: Rust runs the shell and Ghostty's engine (`src-tauri/src/terminal/`) and sends screen frames. `src/features/terminal/render/` draws them with WebGL2. `logo.rs` puts the Kraken above the first prompt, as a picture and never as letters.
- **Graph** (`src/features/diagrams/`): the OpenDraw library. Each drawing is a file in `.kraken/drawings`, and follows changes that an agent makes to it.

## Old app

`.context/kraken-electron/` is the old Electron app, kept for reference only. Do not copy its code or follow its `AGENTS.md`. Take only what the user names. Taken so far: logo (app icon only), banner, colors, and the left sidebar, center, right sidebar structure, and the bottom bar (sidebar toggles, location, view switcher).

## T3 Code

`.context/t3code/` is an open-source app (MIT) that runs the same agents. Look there first when an agent behaves in an unexpected way. Not all of its files are in the folder: `git -C .context/t3code show HEAD:<path>` reads the others.

## Rules

The user's current request comes before these.

**Work**
- Before you build anything, check if T3 Code has it (`.context/t3code/`). Learn from how it works, its commands and the problems that it solved, so that we do not reinvent it. The design stays ours.
- Research (T3 Code, the web, how an agent or a tool works) is done only by a subagent with Sonnet 5.6, because it uses fewer tokens. It reports, and does not change files.
- Write the least code that solves the problem. Every changed line traces to the request.
- Search for an existing function, component or token before you add one. Give a reason for each new dependency.
- Never swallow an error. Tell the user what went wrong and how to fix it.
- Comments say why, not what. Format frontend files with `prettier --print-width 120`.

**Structure**
- Imports go one way: `app` → `features` → `ui`, `lib`. Code stays in its feature until a second one needs it.
- Name files after their topic. No `utils`, `helpers` or `common`.

**Vue**
- `<script setup lang="ts">`, in the order script, template, style. Props down, events up.
- Shared state lives in `<name>-store.ts`. Components never call `invoke`; each feature has one typed API file.
- Never use `v-html` on model output, files or terminal text that was not made safe.

**Design**
- Minimal and calm. No boxes, headers or lines that do no work. No glow, no purple gradients.
- Colors, radii, shadows and durations come from `src/styles/tokens.css`. Icons come only from `reicon-vue`, except file types and logos.
- Movement is smooth and never bounces: `glide()` from `src/ui/motion.ts`, 0.16 to 0.36 s. All of it obeys the animations setting, except what shows that work goes on, which has `data-progress`.
- No forms in a modal. What the user writes gets a page in the center or a step in its place (`CommitStep.vue`), and a choice gets a list for the keyboard (`src/ui/list-page.css`). `ConfirmDialog` is only for a yes or no.
- Build our own controls on semantic HTML. Everything works by keyboard and shows its focus.
- Lists have a search and an empty state. What the user can make, they can undo or remove.
- Under the banner (`WelcomeBanner.vue`) stands nothing: no text and no button.
- Copy is short, in sentence case. Buttons say what happens.

**Rust**
- Commands are thin and typed. No `unwrap` on input. Slow work stays off the main thread.
- Everything from the page is untrusted: check paths, never build a shell string.
- The security policy in `tauri.conf.json` applies to built apps only, so check new kinds of resources in a build.

## Before you say it is done

- `pnpm build` passes. If Rust changed, `cargo check` passes.
- UI changes were looked at in the running app, in the dark theme.
- Report what was not checked.
