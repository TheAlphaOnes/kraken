import { onScopeDispose, readonly, shallowRef, watch } from "vue";

/** The time, updated each second while `isRunning` is true. */
export function useClock(isRunning: () => boolean) {
  const now = shallowRef(Date.now());
  let timer: number | undefined;
  watch(
    isRunning,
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
