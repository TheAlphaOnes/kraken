import { inject, onScopeDispose, readonly, shallowRef, watch } from "vue";
import { PAGE_SHOWN } from "./page-shown";

/** The time, updated each second while `isRunning` is true and what shows it can be seen. */
export function useClock(isRunning: () => boolean) {
  const now = shallowRef(Date.now());
  let timer: number | undefined;
  const shown = inject(PAGE_SHOWN, null);
  watch(
    () => (shown?.value ?? true) && isRunning(),
    (running) => {
      window.clearInterval(timer);
      now.value = Date.now();
      if (running) timer = window.setInterval(() => (now.value = Date.now()), 1000);
    },
    { immediate: true },
  );
  onScopeDispose(() => window.clearInterval(timer));
  return readonly(now);
}
