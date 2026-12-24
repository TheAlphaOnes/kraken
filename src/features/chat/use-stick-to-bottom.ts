import { onMounted, onScopeDispose, readonly, shallowRef, type Ref } from "vue";

const NEAR_BOTTOM = 32;
/** A scroll this soon after input is the user's. Covers a swipe that glides. */
const INPUT_TIME = 600;
const INPUTS = ["wheel", "pointerdown", "pointermove", "keydown"] as const;

/** Follows new content, until the user scrolls up to read. With a `start` it waits there. */
export function useStickToBottom(
  scroller: Readonly<Ref<HTMLElement | null>>,
  content: Readonly<Ref<HTMLElement | null>>,
  start?: number,
) {
  const isFollowing = shallowRef(start === undefined);
  let lastTop = 0;
  let lastInput = -Infinity;

  function onScroll() {
    const element = scroller.value;
    if (!element) return;
    const distance = element.scrollHeight - element.clientHeight - element.scrollTop;
    if (distance < NEAR_BOTTOM) isFollowing.value = true;
    // Content that grows adds distance, and content that shrinks moves up by
    // itself. Neither means that the user wants to read something above.
    else if (element.scrollTop < lastTop && performance.now() - lastInput < INPUT_TIME) {
      isFollowing.value = false;
    }
    lastTop = element.scrollTop;
  }

  function follow() {
    isFollowing.value = true;
    scroller.value?.scrollTo({ top: scroller.value.scrollHeight });
  }

  /** Goes to a place that the user asked for, and stays. */
  function leave(go: () => void) {
    isFollowing.value = false;
    go();
  }

  const observer = new ResizeObserver(() => {
    if (isFollowing.value) follow();
  });
  const noteInput = (event: Event) => {
    if (event.type === "pointermove" && !(event as PointerEvent).buttons) return;
    lastInput = performance.now();
  };
  onMounted(() => {
    if (start !== undefined && scroller.value) lastTop = scroller.value.scrollTop = start;
    // The listeners leave with the element.
    for (const type of INPUTS) scroller.value?.addEventListener(type, noteInput, { passive: true });
    if (content.value) observer.observe(content.value);
    if (scroller.value) observer.observe(scroller.value);
  });
  onScopeDispose(() => observer.disconnect());

  return { isFollowing: readonly(isFollowing), onScroll, follow, leave };
}
