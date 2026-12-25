import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";

type Work = () => unknown;

const works = new Set<Work>();
const workAll = () => Promise.allSettled([...works].map((work) => work()));

/** Saves what is not saved yet before the app ends or the page is loaded again. Returns how to take it back. */
export function beforeLeaving(work: Work): () => void {
  works.add(work);
  return () => works.delete(work);
}

/** False when the user stays. */
type Question = () => Promise<boolean>;
let question: Question | null = null;
/** The user has not answered yet. */
let isAsking = false;

/** Asks before the app ends. Returns how to take it back. */
export function askBeforeLeaving(ask: Question): () => void {
  question = ask;
  return () => (question = null);
}

/** Saving takes a moment. One that hangs must not keep the app open. */
const PATIENCE = 2000;

async function leave(): Promise<void> {
  // The app ends by itself when the page says nothing.
  await invoke("leave_later");
  if (isAsking) return;
  isAsking = true;
  // When it cannot tell, the user still wants to leave.
  const leaves = await (question?.() ?? Promise.resolve(true)).catch((reason) => {
    console.error("Could not tell what still runs.", reason);
    return true;
  });
  isAsking = false;
  if (!leaves) return;
  await Promise.race([workAll(), new Promise((resolve) => window.setTimeout(resolve, PATIENCE))]);
  await invoke("leave_now");
}

/** Call it once. The app waits for these saves before it ends, see `src-tauri/src/leaving.rs`. */
export function watchLeaving(): void {
  // A page that loads again waits for nobody, but the app still gets the calls.
  window.addEventListener("pagehide", () => void workAll());
  listen("leaving", leave).catch((reason) => console.error("Could not listen for the end of the app.", reason));
}

export async function restart(): Promise<void> {
  await workAll();
  await invoke("restart_app");
}
