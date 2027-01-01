import { performanceApi } from "./performance-api";

const STEP = 250;
/** From here on, a person sees that the window hangs. */
const LEAST = 250;
/** Longer ones are the computer that slept. */
const MOST = 30_000;

/** Counts how often the window does not answer. WebKit does not tell, but then a timer comes late. Call it once. */
export function watchFreezes(): void {
  let last: number | null = null;
  window.setInterval(() => {
    // The system slows the timers of a window in the back.
    if (document.hidden || !document.hasFocus()) {
      last = null;
      return;
    }
    const now = performance.now();
    const late = last === null ? 0 : now - last - STEP;
    last = now;
    if (late < LEAST || late > MOST) return;
    performanceApi
      .freeze(Math.round(late))
      .catch((reason) => console.error("Could not note that the window hung.", reason));
  }, STEP);
}
