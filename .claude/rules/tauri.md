---
paths:
  - "src-tauri/**"
---

# Tauri and Rust rules

- Commands are thin: validate input, call a plain Rust function, return a typed result.
- Commands that can fail return `Result<T, E>` with a serializable error. No `unwrap` or `expect` on runtime input.
- Keep slow work off the main thread. Use async commands.
- Treat every argument from the webview as untrusted. Resolve and check paths before file access. Never build shell strings from input.
- Grant the narrowest permissions in `capabilities/`. Explain each new permission to the user.
- The content security policy in `tauri.conf.json` applies to built apps only, not to `pnpm tauri dev`. When a feature loads a new kind of resource, check it in a build. Styles may be inline, because the editor and the animations write them, so `style-src` is left out of Tauri's automatic hashes.
- Keep secrets in the OS keychain, never in the frontend, the repository or logs.
- Keep command names and payload types in step with the frontend API file that calls them.
