import { nextTick, onScopeDispose, shallowRef, type Ref } from "vue";
import { motionValue, type MotionValue } from "motion-v";
import { GLIDE, glide } from "../ui/motion";

/** Less is a click with an unsteady hand. */
const START_DISTANCE = 5;
/** This near to the edge of the list, it scrolls. */
const SCROLL_EDGE = 36;
const SCROLL_STEP = 10;

interface Row {
  id: string;
  element: HTMLElement;
  /** Where it stands without the drag, from the top of the list. */
  top: number;
  height: number;
  shift: number;
}

interface Drag {
  rows: Row[];
  from: number;
  to: number;
  startY: number;
  /** The top of the list when the drag began, because scrolling moves it. */
  listTop: number;
  scroller: HTMLElement | null;
}

interface Options {
  /** All rows keep their place from now on, until `end`. */
  start: () => void;
  /** Called before the next render. `move` is missing when the user cancelled. */
  end: (move?: { id: string; side: "before" | "after"; other: string }) => void;
}

function scrollerOf(element: HTMLElement): HTMLElement | null {
  for (let parent = element.parentElement; parent; parent = parent.parentElement) {
    if (["auto", "scroll"].includes(getComputedStyle(parent).overflowY)) return parent;
  }
  return null;
}

/**
 * Lets the user drag the rows of a list, which have their id in `data-row`.
 * It uses the pointer and not the drag and drop of HTML, which the window keeps
 * for files.
 */
export function useDraggedRows(list: Readonly<Ref<HTMLElement | null>>, { start, end }: Options) {
  const dragged = shallowRef<string | null>(null);
  const offsets = new WeakMap<HTMLElement, MotionValue<number>>();
  let pressed: { id: string; y: number; pointer: number } | null = null;
  let drag: Drag | null = null;
  let pointerY = 0;
  let frame = 0;

  const elements = () => [...(list.value?.querySelectorAll<HTMLElement>("[data-row]") ?? [])];

  function offsetOf(element: HTMLElement): MotionValue<number> {
    let offset = offsets.get(element);
    if (!offset) {
      offset = motionValue(0);
      offset.on("change", (y) => (element.style.transform = y === 0 ? "" : `translateY(${y}px)`));
      offsets.set(element, offset);
    }
    return offset;
  }

  /** Changes the order, and lets each row glide from where it was seen to its new place. */
  async function rearrange(change: () => void): Promise<void> {
    const listTop = () => list.value?.getBoundingClientRect().top ?? 0;
    const before = new Map(elements().map((row) => [row, row.getBoundingClientRect().top - listTop()]));
    change();
    await nextTick();
    for (const row of elements()) {
      const seen = before.get(row);
      if (seen === undefined) continue;
      const offset = offsetOf(row);
      const place = row.getBoundingClientRect().top - listTop() - offset.get();
      if (Math.abs(seen - place) < 0.5) {
        offset.jump(0);
        continue;
      }
      offset.jump(seen - place);
      glide(offset, 0, GLIDE.quick);
    }
  }

  function press(event: PointerEvent, id: string): void {
    if (event.button !== 0 || event.ctrlKey || drag) return;
    pressed = { id, y: event.clientY, pointer: event.pointerId };
    window.addEventListener("pointermove", move);
    window.addEventListener("pointerup", release);
    window.addEventListener("pointercancel", cancel);
  }

  function begin(): void {
    if (!pressed || !list.value) return;
    const listTop = list.value.getBoundingClientRect().top;
    const rows = elements().map((element) => {
      const { top, height } = element.getBoundingClientRect();
      // A row can still glide from the drag before this one.
      return { id: element.dataset.row!, element, top: top - listTop - offsetOf(element).get(), height, shift: 0 };
    });
    const from = rows.findIndex(({ id }) => id === pressed?.id);
    if (from < 0 || rows.length < 2) return forget();
    list.value.setPointerCapture(pressed.pointer);
    drag = { rows, from, to: from, startY: pressed.y, listTop, scroller: scrollerOf(list.value) };
    dragged.value = pressed.id;
    window.addEventListener("keydown", handleKey, true);
    start();
    frame = requestAnimationFrame(scroll);
  }

  function move(event: PointerEvent): void {
    if (event.pointerId !== pressed?.pointer) return;
    pointerY = event.clientY;
    if (!drag && Math.abs(pointerY - pressed.y) >= START_DISTANCE) begin();
    follow();
  }

  function follow(): void {
    if (!drag || !list.value) return;
    const { rows, from, startY, listTop } = drag;
    const row = rows[from];
    const last = rows[rows.length - 1];
    const scrolled = listTop - list.value.getBoundingClientRect().top;
    const wanted = row.top + pointerY - startY + scrolled;
    const top = Math.min(Math.max(wanted, rows[0].top), last.top + last.height - row.height);
    offsetOf(row.element).jump(top - row.top);

    // A row makes room once the dragged one covers its middle.
    const above = rows.slice(0, from).filter((other) => top < other.top + other.height / 2);
    const below = rows.slice(from + 1).filter((other) => top + row.height > other.top + other.height / 2);
    drag.to = from - above.length + below.length;
    const step =
      from + 1 < rows.length
        ? rows[from + 1].top - row.top
        : row.top + row.height - (rows[from - 1].top + rows[from - 1].height);
    for (const other of rows) {
      if (other === row) continue;
      const shift = above.includes(other) ? step : below.includes(other) ? -step : 0;
      if (shift === other.shift) continue;
      other.shift = shift;
      glide(offsetOf(other.element), shift, GLIDE.fast);
    }
  }

  function scroll(): void {
    if (!drag) return;
    if (drag.scroller) {
      const { top, bottom } = drag.scroller.getBoundingClientRect();
      const past = Math.max(pointerY - (bottom - SCROLL_EDGE), 0) || Math.min(pointerY - (top + SCROLL_EDGE), 0);
      const before = drag.scroller.scrollTop;
      drag.scroller.scrollTop += Math.max(-1, Math.min(1, past / SCROLL_EDGE)) * SCROLL_STEP;
      if (drag.scroller.scrollTop !== before) follow();
    }
    frame = requestAnimationFrame(scroll);
  }

  function release(event: PointerEvent): void {
    if (event.pointerId !== pressed?.pointer) return;
    if (!drag) return forget();
    const { rows, from, to } = drag;
    const other = rows[to];
    ignoreClick();
    settle(to === from ? undefined : { id: rows[from].id, side: to < from ? "before" : "after", other: other.id });
  }

  function cancel(): void {
    if (drag) settle();
    else forget();
  }

  function settle(change?: Parameters<Options["end"]>[0]): void {
    forget();
    void rearrange(() => end(change));
  }

  function forget(): void {
    if (drag && pressed && list.value?.hasPointerCapture(pressed.pointer)) {
      list.value.releasePointerCapture(pressed.pointer);
    }
    cancelAnimationFrame(frame);
    pressed = null;
    drag = null;
    dragged.value = null;
    window.removeEventListener("pointermove", move);
    window.removeEventListener("pointerup", release);
    window.removeEventListener("pointercancel", cancel);
    window.removeEventListener("keydown", handleKey, true);
  }

  /** Letting go is also a click, which would open the session. */
  function ignoreClick(): void {
    const ignore = (event: MouseEvent) => event.stopPropagation();
    window.addEventListener("click", ignore, true);
    window.setTimeout(() => window.removeEventListener("click", ignore, true));
  }

  function handleKey(event: KeyboardEvent): void {
    if (event.key !== "Escape") return;
    event.preventDefault();
    event.stopPropagation();
    // The button is still down, so its click comes later.
    window.addEventListener("pointerup", ignoreClick, { once: true });
    cancel();
  }

  onScopeDispose(() => {
    if (drag) end();
    forget();
  });

  return { dragged, press, rearrange };
}
