import { onScopeDispose, readonly, shallowRef, watch, type Ref } from "vue";

/** How close to the end still counts as there. */
const AT_BOTTOM = 1;
/** How close the user must scroll to follow again. While text comes, the end itself moves away. */
const NEAR_BOTTOM = 40;
/** How far the scroll must move before it is someone's doing, not rounding. */
const MOVED = 0.5;
const INPUTS = ["wheel", "pointerdown", "pointermove", "keydown", "touchstart", "touchmove"] as const;
const FIELDS = "input, textarea, select, [contenteditable], [role=listbox], [role=radiogroup]";

/** Follows new content, until the user scrolls up to read. With a `start` it waits there. */
export function useStickToBottom(
  scroller: Readonly<Ref<HTMLElement | null>>,
  content: Readonly<Ref<HTMLElement | null>>,
  start?: number,
) {
  const isFollowing = shallowRef(start === undefined);
  let lastTop = start ?? 0;
  /** The sizes at the last look. When they changed, the browser can have moved the scroll by itself. */
  let lastSize = "";
  let lastDistance = 0;
  /** The pointer is down, such as on the scrollbar. */
  let isHeld = false;
  let touchY: number | null = null;
  /** Set while a scroll goes where the user asked to go, so that it does not resume following. */
  let isStaying = false;
  let stayFrame = 0;

  const sizeOf = (element: HTMLElement) => `${element.scrollHeight} ${element.clientHeight}`;
  const distanceOf = (element: HTMLElement) => element.scrollHeight - element.clientHeight - element.scrollTop;

  function remember(element: HTMLElement) {
    lastTop = element.scrollTop;
    lastSize = sizeOf(element);
    lastDistance = distanceOf(element);
  }

  function pin() {
    const element = scroller.value;
    if (!element) return;
    element.scrollTop = element.scrollHeight;
    remember(element);
  }

  function onScroll() {
    const element = scroller.value;
    if (!element) return;
    const moved = element.scrollTop - lastTop;
    const distance = distanceOf(element);
    if (isFollowing.value) {
      if (distance > AT_BOTTOM) {
        // Something that folds moves the scroll up too, and new text can come before this event.
        const isByUser = moved < -MOVED && (isHeld || sizeOf(element) === lastSize);
        if (isByUser) isFollowing.value = false;
        else return pin();
      }
    } else if (
      // Only a scroll down by the user does both. Content that shrinks or comes above does one.
      moved > MOVED &&
      distance < lastDistance - MOVED &&
      distance <= NEAR_BOTTOM &&
      !isStaying
    ) {
      isFollowing.value = true;
      return pin();
    }
    remember(element);
  }

  /** Something inside, such as a long output, takes the wheel before the chat does. */
  function scrollsInside(target: EventTarget | null): boolean {
    for (let at = target as Element | null; at && at !== scroller.value; at = at.parentElement) {
      if (at.scrollTop > 0 && /auto|scroll/.test(getComputedStyle(at).overflowY)) return true;
    }
    return false;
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
      const isUp = !wheel.ctrlKey && wheel.deltaY < 0 && Math.abs(wheel.deltaY) > Math.abs(wheel.deltaX);
      // At once, because new text could come before the scroll does.
      if (isUp && element && element.scrollTop > 0 && !scrollsInside(event.target)) isFollowing.value = false;
    } else if (event.type === "pointerdown") {
      isHeld = true;
    } else if (event.type === "keydown") {
      const { key, shiftKey } = event as KeyboardEvent;
      const isUp = ["ArrowUp", "PageUp", "Home"].includes(key) || (key === " " && shiftKey);
      if (isUp && !(event.target as Element).closest(FIELDS)) isFollowing.value = false;
    } else if (event.type === "touchstart") {
      touchY = (event as TouchEvent).touches[0]?.clientY ?? null;
    } else if (event.type === "touchmove") {
      const y = (event as TouchEvent).touches[0]?.clientY;
      if (touchY !== null && y !== undefined && y > touchY) isFollowing.value = false;
      touchY = y ?? null;
    }
  };
  const letGo = () => (isHeld = false);
  window.addEventListener("pointerup", letGo);
  window.addEventListener("pointercancel", letGo);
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
    window.removeEventListener("pointerup", letGo);
    window.removeEventListener("pointercancel", letGo);
  });

  return { isFollowing: readonly(isFollowing), onScroll, follow, leave };
}
