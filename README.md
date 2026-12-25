<p align="center">
  <img src="public/icon.png" alt="KrakenCode" width="140" />
</p>

<h1 align="center">KrakenCode</h1>

<p align="center">
  <b>One harness for controlled software development.</b><br />
  Build systems that you know and trust.
</p>

<p align="center">
  <img alt="Tauri 2" src="https://img.shields.io/badge/Tauri-2-24C8DB?logo=tauri&logoColor=white" />
  <img alt="Vue 3" src="https://img.shields.io/badge/Vue-3.5-42B883?logo=vue.js&logoColor=white" />
  <img alt="TypeScript" src="https://img.shields.io/badge/TypeScript-6-3178C6?logo=typescript&logoColor=white" />
  <img alt="Rust" src="https://img.shields.io/badge/Rust-2024-000000?logo=rust&logoColor=white" />
  <img alt="License" src="https://img.shields.io/badge/license-source--available-9d7cd8" />
</p>

---

## Why

The key to good software is a system that you know and trust. That is what is missing today: people prompt blindly, get a lot of code, and assume that it works.

Writing code has become cheap, easy and fast. System design, architecture and security are now the expensive part, and they are where the trust comes from. So in KrakenCode the work begins there:

1. **Design.** Work out the system in the harness itself, together with the agents, until you know how it works and why.
2. **Build.** Agents take over from there and bring that system to life.
3. **Stay in control.** See each change, decide what an agent may do, and commit only what you chose.

All of it happens in one place: the agents, the drawings, the editor, the terminal, the changes and the pull requests.

## How it works

KrakenCode runs the agent programs you already have installed, with your own login. It never sees or stores a password. Each chat keeps its own agent, model, effort and permission mode, and the agent asks before it edits a file or runs a command.

## Features

- **Many agents, one window.** Claude, Codex, OpenCode and Antigravity, each with its own models, modes and `/` commands.
- **Bring your own agent.** Add any agent that speaks the [Agent Client Protocol](https://agentclientprotocol.com) under Settings, Agents: from the public list, or with a command. An added agent decides by itself when it asks.
- **Subagents.** The work of every subagent is listed under its chat and opens as its own conversation.
- **Editor.** CodeMirror 6 with tabs, syntax highlighting, completion from the open files and quiet file icons.
- **Terminal.** The Ghostty engine in Rust, drawn with WebGL2, with images, text search and the theme's colors.
- **Graph.** OpenDraw diagrams kept in the project, following the changes an agent makes to them.
- **Themes.** Kraken, Black, Rosé Pine, GitHub, One Dark Pro, Dracula, Tokyo Night, Catppuccin and OpenCode, plus your own.
- **Projects are folders.** Chats, notes, drawings and skills live in `.kraken`, and Rust refuses paths outside the folder you chose.
- **Archived sessions.** Put a chat away and its messages leave memory until you open it again.

## Stack

| Part | What it uses |
| --- | --- |
| Desktop shell | Tauri 2, Rust 2024 |
| Frontend | Vue 3.5, TypeScript, Vite, Pinia |
| Editor | CodeMirror 6, Shiki |
| Terminal | Ghostty's engine, WebGL2 |
| Graph | OpenDraw |
| Package manager | pnpm |

## Getting started

You need Node.js, pnpm, Rust and the Tauri prerequisites for your system.

The terminal engine is built once per machine, before the first Rust build:

- **Apple silicon Mac:** run `scripts/build-ghostty-vt.sh`. It brings its own Zig.
- **Windows, Linux and Intel Macs:** install [Zig 0.15.2](https://ziglang.org/download/) and put it in your `PATH`. Cargo then builds the engine by itself. The script does not run there.

```bash
pnpm install
pnpm tauri dev                # Vite on port 1420
```

Build the app:

```bash
pnpm build
pnpm tauri build
```

Check the code:

```bash
pnpm build
cargo check --manifest-path src-tauri/Cargo.toml
cargo test --manifest-path src-tauri/Cargo.toml
```

## Project layout

```
src/
  app/          the shell, the sidebars, the bottom bar and the views
  features/     chat, editor, terminal, diagrams, themes, settings, project
  lib/          settings, theme painting, platform helpers
  styles/       tokens and the base styles
  ui/           buttons, menus, dialogs, motion and file icons
src-tauri/
  src/agents/   the Claude, Codex, OpenCode and Antigravity drivers, and ACP for the others
  src/project/  the project files and .kraken
  src/terminal/ the Ghostty engine and the screen frames
```

## Contributing

Issues and pull requests are welcome. Keep a change small, follow the rules in `.claude/rules/`, and run `pnpm build` and the Rust tests before you open a pull request. If you add an agent, it is one file in `src-tauri/src/agents/`, one entry in `driver.rs` and one entry in `src/features/chat/agents/index.ts`.

## License

KrakenCode is source-available. You may read, fork and change the code, and contribute it back. You may not resell it, repackage it, publish builds of it, or use it commercially without written permission. See [LICENSE](LICENSE) for the full terms.
