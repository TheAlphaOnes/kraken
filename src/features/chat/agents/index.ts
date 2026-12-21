import type { Agent } from "./agent";
import { localAgent } from "./local-agent";

/** Everything that can answer. The ids are those in `driver.rs`. */
export const AGENTS: readonly Agent[] = [
  localAgent("claude", "Claude"),
  localAgent("codex", "Codex"),
  localAgent("opencode", "OpenCode"),
];
