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
  /** Where it stands without the drag, from the start of the list. */
  start: number;
  size: number;
  shift: number;
}

interface Drag {
  rows: Row[];
  from: number;
  to: number;
  /** The start of the list when the drag began, because scrolling moves it. */
  listStart: number;
  scroller: HTMLElement | null;
  /** The pointer is beside the list and carries the row somewhere else. */
  isOut: boolean;
}

interface Point {
  x: number;
  y: number;
}

interface Options {
  /** All rows keep their place from now on, until `end`. */
  start: () => void;
  /** Called before the next render. `move` is missing when the user cancelled. */
  end: (move?: { id: string; side: "before" | "after"; other: string }) => void;
  /** The way the rows stand. */
  axis?: "x" | "y";
  /** False while the order cannot change. A row can then only be carried out. */
  canReorder?: () => boolean;
  /** Takes a row to something beside the list. Without it, the rows stay in there. */
  carry?: {
    /** Null when the row is back in the list, or the drag is over. */
    over: (id: string, at: Point | null) => void;
    drop: (id: string) => void;
  };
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
export function useDraggedRows(
  list: Readonly<Ref<HTMLElement | null>>,
  { start, end, axis = "y", canReorder = () => true, carry }: Options,
) {
  const dragged = shallowRef<string | null>(null);
  const offsets = new WeakMap<HTMLElement, MotionValue<number>>();
  let pressed: { id: string; at: Point; pointer: number } | null = null;
  let drag: Drag | null = null;
  let pointer: Point = { x: 0, y: 0 };
  let frame = 0;

  const startOf = (rect: DOMRect) => (axis === "x" ? rect.left : rect.top);
  const sizeOf = (rect: DOMRect) => (axis === "x" ? rect.width : rect.height);
  const listStart = () => (list.value ? startOf(list.value.getBoundingClientRect()) : 0);

  const elements = () => [...(list.value?.querySelectorAll<HTMLElement>("[data-row]") ?? [])];

  function offsetOf(element: HTMLElement): MotionValue<number> {
    let offset = offsets.get(element);
    if (!offset) {
      offset = motionValue(0);
      offset.on(
        "change",
        (by) => (element.style.transform = by === 0 ? "" : `translate${axis.toUpperCase()}(${by}px)`),
      );
      offsets.set(element, offset);
    }
    return offset;
  }

  /** Changes the order, and lets each row glide from where it was seen to its new place. */
  async function rearrange(change: () => void): Promise<void> {
    const before = new Map(elements().map((row) => [row, startOf(row.getBoundingClientRect()) - listStart()]));
    change();
    await nextTick();
    for (const row of elements()) {
      const seen = before.get(row);
      if (seen === undefined) continue;
      const offset = offsetOf(row);
      const place = startOf(row.getBoundingClientRect()) - listStart() - offset.get();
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
    pressed = { id, at: { x: event.clientX, y: event.clientY }, pointer: event.pointerId };
    window.addEventListener("pointermove", move);
    window.addEventListener("pointerup", release);
    window.addEventListener("pointercancel", cancel);
  }

  function begin(): void {
    if (!pressed || !list.value) return;
    const rows = elements().map((element) => {
      const rect = element.getBoundingClientRect();
      // A row can still glide from the drag before this one.
      const start = startOf(rect) - listStart() - offsetOf(element).get();
      return { id: element.dataset.row!, element, start, size: sizeOf(rect), shift: 0 };
    });
    const from = rows.findIndex(({ id }) => id === pressed?.id);
    if (from < 0 || (rows.length < 2 && !carry)) return forget();
    list.value.setPointerCapture(pressed.pointer);
    drag = {
      rows,
      from,
      to: from,
      listStart: listStart(),
      scroller: axis === "y" ? scrollerOf(list.value) : null,
      isOut: false,
    };
    dragged.value = pressed.id;
    window.addEventListener("keydown", handleKey, true);
    start();
    frame = requestAnimationFrame(scroll);
  }

  function move(event: PointerEvent): void {
    if (event.pointerId !== pressed?.pointer) return;
    pointer = { x: event.clientX, y: event.clientY };
    const [dx, dy] = [pointer.x - pressed.at.x, pointer.y - pressed.at.y];
    const distance = carry ? Math.hypot(dx, dy) : Math.abs(axis === "x" ? dx : dy);
    if (!drag && distance >= START_DISTANCE) begin();
    follow();
  }

  function follow(): void {
    if (!drag || !pressed || !list.value) return;
    const { rows, from } = drag;
    const row = rows[from];
    const last = rows[rows.length - 1];
    const wasOut = drag.isOut;
    drag.isOut = Boolean(carry) && isBeside(list.value.getBoundingClientRect());
    if (drag.isOut) carry?.over(row.id, pointer);
    else if (wasOut) carry?.over(row.id, null);

    // The list stands as if nothing was dragged while the row is somewhere else.
    const isStill = drag.isOut || !canReorder();
    const scrolled = drag.listStart - listStart();
    const wanted = row.start + pointer[axis] - pressed.at[axis] + scrolled;
    const start = isStill ? row.start : Math.min(Math.max(wanted, rows[0].start), last.start + last.size - row.size);
    if (!isStill) offsetOf(row.element).jump(start - row.start);
    else if (!wasOut) glide(offsetOf(row.element), 0, GLIDE.fast);

    // A row makes room once the dragged one covers its middle.
    const before = isStill ? [] : rows.slice(0, from).filter((other) => start < other.start + other.size / 2);
    const after = isStill
      ? []
      : rows.slice(from + 1).filter((other) => start + row.size > other.start + other.size / 2);
    drag.to = from - before.length + after.length;
    const next = rows[from + 1];
    const previous = rows[from - 1];
    const step = next ? next.start - row.start : previous ? row.start + row.size - (previous.start + previous.size) : 0;
    for (const other of rows) {
      if (other === row) continue;
      const shift = before.includes(other) ? step : after.includes(other) ? -step : 0;
      if (shift === other.shift) continue;
      other.shift = shift;
      glide(offsetOf(other.element), shift, GLIDE.fast);
    }
  }

  /** Not above or below it, where a long list only scrolls. */
  function isBeside({ left, right }: DOMRect): boolean {
    return pointer.x < left || pointer.x > right;
  }

  function scroll(): void {
    if (!drag) return;
    if (drag.scroller && !drag.isOut) {
      const { top, bottom } = drag.scroller.getBoundingClientRect();
      const past = Math.max(pointer.y - (bottom - SCROLL_EDGE), 0) || Math.min(pointer.y - (top + SCROLL_EDGE), 0);
      const before = drag.scroller.scrollTop;
      drag.scroller.scrollTop += Math.max(-1, Math.min(1, past / SCROLL_EDGE)) * SCROLL_STEP;
      if (drag.scroller.scrollTop !== before) follow();
    }
    frame = requestAnimationFrame(scroll);
  }

  function release(event: PointerEvent): void {
    if (event.pointerId !== pressed?.pointer) return;
    if (!drag) return forget();
    const { rows, from, to, isOut } = drag;
    const other = rows[to];
    ignoreClick();
    if (isOut) carry?.drop(rows[from].id);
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
    if (drag?.isOut && pressed) carry?.over(pressed.id, null);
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
