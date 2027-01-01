import { reportsApi } from "../features/reports/api";

/** Reports for improvements. Only what the user leaves on is sent, and never code, chats or projects. */

const MOST_IN_A_SESSION = 20;
let watching = false;
let sent = 0;
const seen = new Set<string>();

function short(text: string, max: number): string {
  return text.length > max ? text.slice(0, max) : text;
}

/** A breaking error of the page. The same one once, and not too many. */
export function reportCrash(message: string, stack?: string): void {
  const words = short(message.trim() || "Unknown error", 1000);
  const key = short(words, 200);
  if (seen.has(key) || sent >= MOST_IN_A_SESSION) return;
  seen.add(key);
  sent += 1;
  void reportsApi.crash(words, stack ? short(stack, 8000) : undefined).catch(() => {});
}

/** Tells Rust what the user allows. */
export function setReports(usage: boolean, crash: boolean, performance: boolean): void {
  void reportsApi.set(usage, crash, performance).catch(() => {});
}

/** One basic usage event. */
export function reportEvent(name: string, props?: Record<string, unknown>): void {
  void reportsApi.event(name, props).catch(() => {});
}

/** Listens for what breaks in the page, once. */
export function watchReports(): void {
  if (watching) return;
  watching = true;
  window.addEventListener("error", (event) => {
    const error = event.error instanceof Error ? event.error : null;
    reportCrash(
      event.message || error?.message || "Unknown error",
      error?.stack ?? `${event.filename}:${event.lineno}:${event.colno}`,
    );
  });
  window.addEventListener("unhandledrejection", (event) => {
    const error = event.reason instanceof Error ? event.reason : null;
    reportCrash(error?.message ?? String(event.reason ?? "Unhandled rejection"), error?.stack);
  });
}
