import type { Agent } from "./agent";
import { localAgent } from "./local-agent";

/** The agents that come with the app. The ids are those in `driver.rs`. The user chooses which ones show, and can add others. */
export const BUILT_IN: readonly Agent[] = [
  localAgent("claude", "Claude"),
  localAgent("codex", "Codex"),
  localAgent("opencode", "OpenCode"),
  localAgent("antigravity", "Antigravity"),
  localAgent("cursor", "Cursor"),
  localAgent("grok", "Grok Build"),
  localAgent("sarvam", "Sarvam Code"),
];
