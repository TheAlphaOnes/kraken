import { invoke } from "@tauri-apps/api/core";

/** The typed edge to `src-tauri/src/reports.rs`. */

/** What goes out, to the letter. */
export interface Report {
  /** In milliseconds. Null while it waits. */
  at: number | null;
  kind: "usage" | "crash" | "performance";
  body: Record<string, unknown>;
  /** The website knows whose it is. */
  withAccount: boolean;
}

export const reportsApi = {
  /** Everything that went out, the newest first, and that waits. */
  read: () => invoke<{ waiting: Report[]; sent: Report[]; canSend: boolean }>("reports_read"),
  /** What the user allows to be sent. Everything starts on. */
  set: (usage: boolean, crash: boolean, performance: boolean) =>
    invoke<void>("reports_set", { usage, crash, performance }),
  /** One basic usage event, such as that the app opened or a view did. */
  event: (name: string, props?: Record<string, unknown>) =>
    invoke<void>("reports_event", { name, props: props ?? null }),
  /** A breaking error of the page. */
  crash: (message: string, stack?: string) => invoke<void>("reports_crash", { message, stack: stack ?? null }),
};
