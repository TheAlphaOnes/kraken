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

/** Call it once. The app waits for these saves before it ends, see `src-tauri/src/leaving.rs`. */
export function watchLeaving(): void {
  // A page that loads again waits for nobody, but the app still gets the calls.
  window.addEventListener("pagehide", () => void workAll());
  listen("leaving", async () => {
    await workAll();
    await invoke("leave_now");
  }).catch((reason) => console.error("Could not listen for the end of the app.", reason));
}

export async function restart(): Promise<void> {
  await workAll();
  await invoke("restart_app");
}
