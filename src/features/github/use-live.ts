import { onActivated, onBeforeUnmount, onDeactivated, onMounted } from "vue";

/** Asks again and again, but only while something still changes and the user can see it. */
export function useLive(pause: number, isNeeded: () => boolean, ask: () => Promise<unknown>): void {
  let timer: ReturnType<typeof setTimeout> | undefined;
  const stop = () => clearTimeout(timer);
  function start() {
    stop();
    timer = setTimeout(async () => {
      const mine = timer;
      if (!document.hidden && isNeeded()) await ask();
      // It was stopped or started again in the meantime.
      if (mine === timer) start();
    }, pause);
  }
  const end = () => {
    stop();
    timer = undefined;
  };
  onMounted(start);
  onActivated(start);
  onDeactivated(end);
  onBeforeUnmount(end);
}
