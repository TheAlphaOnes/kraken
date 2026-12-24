# KrakenCode

Desktop app: Tauri 2 (Rust, edition 2024), Vue 3.5, TypeScript, Vite. Package manager: pnpm.

## Commands

- `scripts/build-ghostty-vt.sh`: build the terminal engine. Once per machine, before the first Rust build
- `pnpm tauri dev`: run the desktop app (Vite on port 1420, fixed)
- `pnpm build`: type-check and build the frontend
- `cargo check --manifest-path src-tauri/Cargo.toml`: check the Rust code
- `cargo test --manifest-path src-tauri/Cargo.toml`: test the project files, the agents, and the terminal's input, images and text search. Add `-- --ignored` to also start the installed agents, without a prompt

## Parts

- **State**: Pinia. Each feature keeps its shared state in `<name>-store.ts`. The settings are in `src/lib/settings.ts`.
- **Views** fill the center: Agent, Editor, Graph, Terminal, Settings (`src/app/views.ts`).
- **Left sidebar** (`src/app/ProjectList.vue`): the projects, the chats inside each one, and settings. Put nothing else there.
- **Projects**: a project is a folder. Chats, drawings, terminals, open files and notes belong to one project. Every command names its project by path, and Rust refuses a path that the user did not choose in the folder dialog. `src/features/project/project-store.ts` has the list and the open one.
- **`.kraken`** (`src-tauri/src/project/kraken.rs`, `src/features/project/kraken-api.ts`): a folder in the project, made at the first save. `chats/` and `notes/` are private (its `.gitignore`), `drawings/` can be committed, `skills/<name>/SKILL.md` are offered to every agent after `$`.
- **Project files** (`src/features/project/`): the file tree, in the right sidebar of the Editor. Rust reads and writes them, and refuses paths outside the project (`src-tauri/src/project/`).
- **Right sidebar**: what belongs to the current view. Agent: the scratchpad (`src/features/scratchpad/`), one per project. Editor: the file tree. Graph and Terminal: the open sessions, with `src/ui/SessionList.vue`.
- **Editor** (`src/features/editor/`): CodeMirror 6. `open-files-store.ts` owns the open files, shown as tabs above the bottom bar, and keeps unsaved changes between launches. `language-of.ts` picks the language of a file: CodeMirror's, or Shiki's colors where it has none. `completion.ts` suggests names from the open files.
- **File icons** (`src/ui/file-icons/`): the Catppuccin pack. Every other icon is from reicon.
- **Themes** (`src/features/themes/`): Kraken, Black, and the user's own, made in the settings or loaded from a file, see `docs/themes.md`.
- **Chat** (`src/features/chat/`): Claude, Codex, OpenCode, Antigravity or an agent that the user added answers. `agents/agent.ts` is what the chat needs from each, `agents/index.ts` lists those of the app, `agents/agents-store.ts` has all. Each chat keeps its own agent, model, effort and permission mode (`Setup` in `agents/agents-store.ts`, saved in the chat file). The modes and the `/` commands are the agent's own, from its driver. `$` offers the skills of the agent. Subagents are listed under their chat in the left sidebar. `AgentLogo.vue` has the logos, and an icon for the added ones. `AddAgent.vue` adds one, in the settings.
- **Chat files** (`chat-file.ts`, `chats-store.ts`): one `.jsonl` per chat. After a restart the agent gets the earlier messages as text.
- **Agents** (`src-tauri/src/agents/`): runs the Claude, Codex, OpenCode and Antigravity programs that the user installed, with the user's own login. KrakenCode never sees or stores a login. They ask before they edit or run something. `protocol.rs` is the contract, each agent is one file, `driver.rs` lists them. A new agent is one file and one entry there, and one entry in `agents/index.ts`.
- **ACP** (`src-tauri/src/agents/acp.rs`): the Agent Client Protocol, version 1. OpenCode and Antigravity use it, and only say where they differ (`Dialect`). Every agent that the user added uses it as it is. A reply can go on after the prompt is answered, while subagents work.
- **Added agents** (`added.rs`, `registry.rs`): from the public list of ACP agents, or a command that the user enters. Rust keeps what each one runs in `agents.json` in the config folder, and asks in a dialog of the system before it adds one. The page only sends its id.
- **Terminal**: Rust runs the shell and Ghostty's engine (`src-tauri/src/terminal/`) and sends screen frames. `src/features/terminal/render/` draws them with WebGL2.
- **Graph** (`src/features/diagrams/`): the OpenDraw library. Each drawing is a file in `.kraken/drawings`, and follows changes that an agent makes to it.

## Old app

`.context/kraken-electron/` is the old Electron app, kept for reference only. Do not copy its code or follow its `AGENTS.md`. Take only what the user names. Taken so far: logo (app icon only), banner, colors, and the left sidebar, center, right sidebar structure, and the bottom bar (sidebar toggles, location, view switcher).

## T3 Code

`.context/t3code/` is an open-source app (MIT) that runs the same agents. Look there first when an agent behaves in an unexpected way.

## Rules

Detailed rules are in `.claude/rules/`:

- `coding.md`: how to work and where code belongs (always loaded)
- `vue.md`: Vue and TypeScript (loaded for `src/`)
- `design.md`: UI, motion, accessibility, copy (loaded for `src/`)
- `tauri.md`: Rust, commands, permissions (loaded for `src-tauri/`)

The rules are the short form. The skills in `.claude/skills/` hold the detail. When two sources disagree, use this order:

1. The user's current request
2. `.claude/rules/`
3. `maya-design`
4. The other skills

## Which skill to load

| Task | Skill |
| --- | --- |
| Non-trivial code, new files, refactors | `coding-guidelines` |
| Any Vue work | `vue-best-practices` |
| Building or restyling UI | `maya-design`, then the reference file for the task |
| New screen or visual direction | `frontend-design` |
| UI review | `userinterface-wiki` |
| Marketing or landing page only, not app screens | `design-taste-frontend` |
| Error messages, tool descriptions, agent prompts | `asd-ste100` |
| Isometric line illustrations | `hairline-create`, `hairline-adopt` |

## Before you say it is done

- `pnpm build` passes. If Rust changed, `cargo check` passes.
- UI changes were looked at in the running app, in the dark theme.
- Report what was not checked.
