import { onScopeDispose, readonly, shallowRef, watch, type Ref } from "vue";

/** How close to the end still counts as there. */
const AT_BOTTOM = 1;
/** How far the scroll must move before it is someone's doing, not rounding. */
const MOVED = 0.5;
const INPUTS = ["wheel", "pointerdown", "pointermove", "keydown", "touchstart", "touchmove"] as const;

/** Follows new content, until the user scrolls up to read. With a `start` it waits there. */
export function useStickToBottom(
  scroller: Readonly<Ref<HTMLElement | null>>,
  content: Readonly<Ref<HTMLElement | null>>,
  start?: number,
) {
  const isFollowing = shallowRef(start === undefined);
  let lastTop = start ?? 0;
  let touchY: number | null = null;
  /** Set while a scroll goes where the user asked to go, so that it does not resume following. */
  let isStaying = false;
  let stayFrame = 0;

  function pin() {
    const element = scroller.value;
    if (!element) return;
    element.scrollTop = element.scrollHeight;
    lastTop = element.scrollTop;
  }

  /** The user scrolled up themselves, so new content must not pull them back. */
  function leaveByUser() {
    if (isFollowing.value) isFollowing.value = false;
  }

  function onScroll() {
    const element = scroller.value;
    if (!element) return;
    const top = element.scrollTop;
    const distance = element.scrollHeight - element.clientHeight - top;
    if (isFollowing.value) {
      // Content that shrinks moves the top up by itself, but lands on the end.
      if (top < lastTop - MOVED && distance > AT_BOTTOM) isFollowing.value = false;
      // Content that grows, or a viewport that changed, must keep us at the end.
      else if (distance > AT_BOTTOM) pin();
    } else if (
      // Shrinking content moves the top up. Only a scroll down by the user brings the end closer.
      top > lastTop + MOVED &&
      distance <= AT_BOTTOM &&
      !isStaying
    ) {
      isFollowing.value = true;
    }
    lastTop = element.scrollTop;
  }

  function follow() {
    isFollowing.value = true;
    isStaying = false;
    pin();
  }

  /** Goes to a place that the user asked for, and stays. */
  function leave(go: () => void) {
    isFollowing.value = false;
    isStaying = true;
    cancelAnimationFrame(stayFrame);
    // The scroll from `go` comes before the next frame ends.
    stayFrame = requestAnimationFrame(() => {
      stayFrame = requestAnimationFrame(() => (isStaying = false));
    });
    go();
  }

  const observer = new ResizeObserver(() => {
    if (isFollowing.value) pin();
  });
  const noteInput = (event: Event) => {
    if (event.type === "pointermove" && !(event as PointerEvent).buttons) return;
    isStaying = false;
    const element = scroller.value;
    if (event.type === "wheel") {
      const wheel = event as WheelEvent;
      if (!wheel.ctrlKey && wheel.deltaY < 0 && element && element.scrollTop > 0) leaveByUser();
    } else if (event.type === "keydown") {
      const key = (event as KeyboardEvent).key;
      if (key === "ArrowUp" || key === "PageUp" || key === "Home" || (key === " " && (event as KeyboardEvent).shiftKey)) {
        leaveByUser();
      }
    } else if (event.type === "touchstart") {
      touchY = (event as TouchEvent).touches[0]?.clientY ?? null;
    } else if (event.type === "touchmove") {
      const y = (event as TouchEvent).touches[0]?.clientY;
      if (touchY !== null && y !== undefined && y > touchY) leaveByUser();
      touchY = y ?? null;
    }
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
  onScopeDispose(() => {
    observer.disconnect();
    cancelAnimationFrame(stayFrame);
  });

  return { isFollowing: readonly(isFollowing), onScroll, follow, leave };
}
