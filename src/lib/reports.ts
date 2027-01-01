import { reportsApi } from "./reports-api";

/** Reports for improvements. Only what the user leaves on is sent, and never code, chats or projects. */

const MOST_IN_A_SESSION = 20;
let watching = false;
let sent = 0;
const seen = new Set<string>();

/** Not for the user, who can do nothing about it, and not as a report, which would fail the same way. */
const unsent = (reason: unknown) => console.warn("A report for improvements was not kept.", reason);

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
  void reportsApi.crash(words, stack ? short(stack, 8000) : undefined).catch(unsent);
}

/** Tells Rust what the user allows. */
export function setReports(usage: boolean, crash: boolean, performance: boolean): void {
  void reportsApi.set(usage, crash, performance).catch(unsent);
}

/** One basic usage event. */
export function reportEvent(name: string, props?: Record<string, unknown>): void {
  void reportsApi.event(name, props).catch(unsent);
}

/**
 * What failed, without what it failed on: Rust rejects with words for the user, which can name a file, a branch or a
 * chat after the first mark.
 */
function kindOf(reason: unknown): string {
  return String(reason ?? "Unknown error").split(/[:"'“‘`\n(]|(?:^|\s)[/~]/)[0];
}

/** What Vue catches in a component. In a built app it only writes it to the console, so no listener hears of it. */
export function reportComponentError(reason: unknown, place: string): void {
  console.error(reason);
  const error = reason instanceof Error ? reason : null;
  reportCrash(error ? `${error.name}: ${error.message}` : kindOf(reason), error?.stack ?? place);
}

/** Listens for what breaks in the page, once. */
export function watchReports(): void {
  if (watching) return;
  watching = true;
  window.addEventListener("error", (event) => {
    const error = event.error instanceof Error ? event.error : null;
    reportCrash(
      error ? `${error.name}: ${error.message}` : kindOf(event.message),
      error?.stack ?? `${event.filename}:${event.lineno}:${event.colno}`,
    );
  });
  window.addEventListener("unhandledrejection", (event) => {
    const error = event.reason instanceof Error ? event.reason : null;
    reportCrash(error ? `${error.name}: ${error.message}` : kindOf(event.reason), error?.stack);
  });
}
