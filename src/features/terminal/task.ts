import type { BackgroundTask } from "../chat/agents/agent";

export const taskKey = (task: BackgroundTask) => `${task.source}:${task.id}`;

export const OUTCOMES: Record<BackgroundTask["status"], string> = {
  running: "running",
  stopping: "Stopping…",
  ended: "Ended",
  failed: "Failed",
  stopped: "Stopped",
};
