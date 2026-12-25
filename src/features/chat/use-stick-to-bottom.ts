import { onScopeDispose, readonly, shallowRef, watch, type Ref } from "vue";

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
  let lastTop = start ?? 0;
  let lastHeight = 0;
  let lastInput = -Infinity;

  function onScroll() {
    const element = scroller.value;
    if (!element) return;
    const distance = element.scrollHeight - element.clientHeight - element.scrollTop;
    if (distance < NEAR_BOTTOM) isFollowing.value = true;
    // Content that grows adds distance, and content that shrinks moves up by
    // itself. Neither means that the user wants to read something above. The
    // scrollbar and some keys tell no input, but the content is as high as before.
    else if (
      element.scrollTop < lastTop &&
      (element.scrollHeight >= lastHeight || performance.now() - lastInput < INPUT_TIME)
    ) {
      isFollowing.value = false;
    }
    lastTop = element.scrollTop;
    lastHeight = element.scrollHeight;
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
  // The chat makes them again after it showed a subagent or the browser in their place.
  watch(
    [scroller, content],
    ([scroller, content]) => {
      observer.disconnect();
      if (!scroller || !content) return;
      if (!isFollowing.value) scroller.scrollTop = lastTop;
      // The listeners leave with the element.
      for (const type of INPUTS) scroller.addEventListener(type, noteInput, { passive: true });
      observer.observe(content);
      observer.observe(scroller);
    },
    { flush: "post" },
  );
  onScopeDispose(() => observer.disconnect());

  return { isFollowing: readonly(isFollowing), onScroll, follow, leave };
}
