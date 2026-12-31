<p align="center">
  <img src="public/icon.png" alt="KrakenCode" width="128" />
</p>

<h1 align="center">KrakenCode</h1>

<p align="center">
  <b>Build software that you know and trust.</b><br />
  One harness to design your system, let agents build it, and stay in control all the way.
</p>

<p align="center">
  <a href="#why">Why</a> ·
  <a href="#how-it-works">How it works</a> ·
  <a href="#what-you-get">What you get</a> ·
  <a href="#run-it">Run it</a> ·
  <a href="#contributing">Contributing</a>
</p>

---

## Why

You know how it goes. You start a project, pick a starter kit, open an agent, and pour in every idea you have: the clear ones, the unclear ones, the ones you have not thought about yet. It piles up. The app works. Everything seems fine.

But if you care about your craft, there is a quiet fear underneath: **you don't know the system you just built.**

You can ask the agent. What if it misses something? You can read all 13,000 lines to understand your own app. You won't.

Writing code is now cheap, easy and fast. Design, architecture and security are the expensive part, and a better prompt does not pay for them. What is missing is the foundation: **a system that you know, and can trust because you know it.**

KrakenCode is built for that.

## How it works

```mermaid
flowchart LR
  subgraph design["1 · Design — work out the system"]
    graphs["Graph<br/>draw the architecture<br/>next to the code"]
    notes["Scratchpad<br/>notes for the project<br/>beside the chat"]
    context["Context you choose<br/>@ files, drawings, issues<br/>$ skills"]
  end

  subgraph build["2 · Build — hand it to the agents"]
    agents["The agents you already use<br/>Claude, Codex and more<br/>in one window"]
    worktrees["Worktrees<br/>a copy per chat, so that<br/>parallel work never collides"]
    toolbox["One toolbox<br/>MCP servers and skills<br/>for every agent"]
  end

  subgraph know["3 · Know — see what changed"]
    changes["Changes<br/>review each diff<br/>comment · commit"]
    github["Git and GitHub<br/>commits · pull requests<br/>checks · issues"]
    trust["Trust and permissions<br/>a mode per chat, trust<br/>before an agent starts"]
  end

  graphs ~~~ agents ~~~ changes
  notes -->|"the design"| worktrees -->|"the changes"| github
  context ~~~ toolbox ~~~ trust
  trust -.->|"what you understood starts the next change"| context

  classDef design fill:#2a2140,stroke:#7950f2,color:#e8ebf5
  classDef build fill:#1c2a3a,stroke:#1971c2,color:#e8ebf5
  classDef know fill:#1c2a20,stroke:#2f9e44,color:#e8ebf5
  class graphs,notes,context design
  class agents,worktrees,toolbox build
  class changes,github,trust know
```

**1. Design.** Work out the system first, in the same place where it will be built. Draw it, write it down, question it, and let agents help you think.

**2. Build.** Hand the design to the agents. They take over the implementation and bring to life the system that you decided on.

**3. Know.** See what changed, line by line. Comment on it, send it back, or commit it. What you ship is what you understood.

## What you get

### Design it

- **Graph.** Draw your architecture next to your code. Drawings are files in your project, so agents can read them and change them, and you can commit them.
- **Scratchpad.** Notes for each project, always beside the chat.
- **Context that you choose.** Bring files, drawings and issues into a message with `@`, and skills with `$`.

### Build it

- **The agents you already use.** Claude, Codex, OpenCode, Antigravity, Cursor, Grok Build and Sarvam Code, in one window. Or add any agent that speaks the [Agent Client Protocol](https://agentclientprotocol.com).
- **Agents that work together.** One agent can give work to another. Every subagent has a conversation of its own that you can open, stop or continue.
- **Worktrees.** Give a chat its own copy of the project, so that parallel work never collides.
- **Steer while it runs.** Correct Claude, Codex or Antigravity in the middle of a reply. For the others, your message waits its turn.
- **One toolbox.** Set up MCP servers once for all agents, and add skills to a project from a searchable catalog.

### Know it

- **Changes.** Review each diff, comment on a line, and commit or discard only the parts you choose.
- **Git and GitHub.** Commits, conflicts, pull requests, checks and issues, without leaving the app. It never pushes by force.
- **Permissions.** Each chat has its own mode, which decides what its agent may do without asking you.
- **Trust.** No agent starts in a folder before you say that you trust it.
- **Usage.** Tokens per day, agent and model, and how close you are to the limits of your plan.

### And the rest of your desk

An editor with tabs and search. A fast terminal on Ghostty's engine, where you can also watch what agents run in the background. A web view with separate profiles. A browser that agents can use to test what they build, while you watch. Themes, including your own.

## Yours stays yours

- KrakenCode runs the agent programs on your computer, with your own login. **It never sees or stores that login.**
- The keys of your MCP servers are kept in the keychain of your system, never in a file.
- Chats and notes are plain files in your project's `.kraken` folder, and Git ignores them by default.

## Run it

You need [Node.js](https://nodejs.org), [pnpm](https://pnpm.io), [Rust](https://rustup.rs), the [Tauri prerequisites](https://tauri.app/start/prerequisites/) for your system, and at least one agent installed.

**1. Build the terminal engine**, once per machine.

- Mac with Apple silicon: run `scripts/build-ghostty-vt.sh`. It brings its own Zig.
- Windows, Linux and Intel Macs: put [Zig 0.15.2](https://ziglang.org/download/) in your `PATH`. Cargo then builds the engine by itself.

**2. Start the app.**

```bash
pnpm install
pnpm tauri dev
```

To build the app for your own use, run `pnpm tauri build`.

## Under the hood

Tauri 2 and Rust run the agents, the terminal, Git and the files. Vue 3.5 and TypeScript draw the app.

```mermaid
flowchart LR
  subgraph window["Vue 3.5 · TypeScript — the window"]
    direction TB
    views["Views<br/>Agent · Editor · Changes<br/>Graph · Terminal · Web<br/>GitHub · Toolbox"]
    sidebars["Sidebars<br/>Sessions on the left<br/>Spaces on the right"]
    chat["Chat<br/>messages · steps · plans<br/>approvals · drafts<br/>subagents · tasks"]
  end

  subgraph core["Tauri 2 · Rust — the core"]
    direction TB
    agents["Agents<br/>one driver per agent<br/>ACP · subagents · tasks"]
    project["Project<br/>files · Git · GitHub<br/>worktrees · trust"]
    servers["Servers<br/>MCP relay<br/>keychain vault"]
    terminal["Terminal<br/>Ghostty VT engine<br/>frames to the webview"]
  end

  subgraph machine["On your machine — what it runs"]
    direction TB
    clis["Agent CLIs<br/>Claude · Codex<br/>OpenCode · Antigravity<br/>Cursor · Grok<br/>Sarvam"]
    git["Git & gh<br/>the user's own programs<br/>never sees a token"]
    mcp["MCP servers<br/>stdio or streamable HTTP<br/>keys in the system keychain"]
    shell["Your shell<br/>zsh, bash, fish<br/>background tasks too"]
  end

  window -->|"invoke · events"| core
  agents -->|"stdio · ACP"| clis
  project -->|"git · gh"| git
  servers -->|"relay"| mcp
  terminal -->|"pty"| shell

  classDef vue fill:#2a2140,stroke:#7950f2,color:#e8ebf5
  classDef rust fill:#1c2a3a,stroke:#1971c2,color:#e8ebf5
  classDef host fill:#1c2a20,stroke:#2f9e44,color:#e8ebf5
  class views,sidebars,chat vue
  class agents,project,servers,terminal rust
  class clis,git,mcp,shell host
```

```
src/
  app/            the window, the sidebars and the views
  features/       chat, changes, diagrams, editor, terminal, toolbox and more
  ui/  lib/       shared controls and helpers
src-tauri/src/
  agents/         one file for each agent, and the protocol they share
  project/        files, Git, GitHub and worktrees
  servers/        MCP servers
  terminal/       Ghostty's engine
```

Making a theme? See [docs/themes.md](docs/themes.md).

## Where it began

Kraken began in 2025 as a code editor on Electron: driven by the keyboard, minimal, with an AI chat inside ([video](https://www.youtube.com/watch?v=s6PZ1a75wm8)). KrakenCode is the same idea, built again from the ground up. The history of that first editor is part of this repository, and its last version is in the branch `legacy-electron`, under the MIT license that it had.

## Contributing

Issues and pull requests are welcome. Keep a change small, and follow the rules in [CLAUDE.md](CLAUDE.md). Before you open a pull request, run:

```bash
pnpm build
cargo test --manifest-path src-tauri/Cargo.toml
```

A new agent is one file in `src-tauri/src/agents/`, one entry in `driver.rs` there, and one entry in `src/features/chat/agents/index.ts`.

## Credits

The cat is the classic Neko, with the drawings of [oneko.js](https://github.com/adryd325/oneko.js) ([MIT](public/licenses/neko.txt)).

## License

KrakenCode is source-available. You may read, fork and change the code for your own use, and contribute back. You may not sell it, repackage it, publish builds of it or use it commercially without written permission. The full terms are in [LICENSE](LICENSE).
