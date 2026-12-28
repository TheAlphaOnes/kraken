import { nextTick, onScopeDispose, shallowRef, type Ref } from "vue";
import { motionValue, type MotionValue } from "motion-v";
import { GLIDE, glide } from "../../ui/motion";

/** Less is a click with an unsteady hand. */
const START_DISTANCE = 5;

interface Carry {
  id: string;
  pointer: number;
  startX: number;
  startY: number;
  element: HTMLElement;
}

/**
 * Lets the user carry a chat (`data-chat`) from one computer (`data-node`) to another. It uses the pointer and not
 * the drag and drop of HTML, which the window keeps for files.
 */
export function useCarriedChat(map: Readonly<Ref<HTMLElement | null>>, drop: (id: string, node: string) => void) {
  /** The id of the chat. */
  const carried = shallowRef<string | null>(null);
  /** The computer below the pointer. */
  const over = shallowRef<string | null>(null);
  const offsets = new WeakMap<HTMLElement, { x: MotionValue<number>; y: MotionValue<number> }>();
  let pressed: Carry | null = null;
  let pointer = { x: 0, y: 0 };

  function offsetOf(element: HTMLElement) {
    let offset = offsets.get(element);
    if (!offset) {
      const [x, y] = [motionValue(0), motionValue(0)];
      const show = () => (element.style.transform = x.get() || y.get() ? `translate(${x.get()}px, ${y.get()}px)` : "");
      x.on("change", show);
      y.on("change", show);
      offsets.set(element, (offset = { x, y }));
    }
    return offset;
  }

  /** Where it stands without being carried. */
  function restOf(element: HTMLElement): { x: number; y: number } {
    const { left, top } = element.getBoundingClientRect();
    const offset = offsetOf(element);
    return { x: left - offset.x.get(), y: top - offset.y.get() };
  }

  /** The place of the chat in its row, so that scrolling does not take it out of the hand. */
  let grip = { x: 0, y: 0 };

  function press(event: PointerEvent, id: string): void {
    if (event.button !== 0 || event.ctrlKey || pressed) return;
    const element = event.currentTarget as HTMLElement;
    pressed = { id, pointer: event.pointerId, startX: event.clientX, startY: event.clientY, element };
    const { left, top } = element.getBoundingClientRect();
    grip = { x: event.clientX - left, y: event.clientY - top };
    window.addEventListener("pointermove", move);
    window.addEventListener("pointerup", release);
    window.addEventListener("pointercancel", cancel);
  }

  function move(event: PointerEvent): void {
    if (!pressed || event.pointerId !== pressed.pointer) return;
    pointer = { x: event.clientX, y: event.clientY };
    if (!carried.value) {
      if (Math.hypot(pointer.x - pressed.startX, pointer.y - pressed.startY) < START_DISTANCE) return;
      carried.value = pressed.id;
      pressed.element.setPointerCapture(pressed.pointer);
      window.addEventListener("keydown", handleKey, true);
      window.addEventListener("scroll", follow, true);
    }
    follow();
  }

  function follow(): void {
    if (!pressed || !carried.value) return;
    const rest = restOf(pressed.element);
    const offset = offsetOf(pressed.element);
    offset.x.jump(pointer.x - grip.x - rest.x);
    offset.y.jump(pointer.y - grip.y - rest.y);
    const nodes = [...(map.value?.querySelectorAll<HTMLElement>("[data-node]") ?? [])];
    const below = nodes.find((node) => {
      const { left, right, top, bottom } = node.getBoundingClientRect();
      return pointer.x >= left && pointer.x <= right && pointer.y >= top && pointer.y <= bottom;
    });
    over.value = below?.dataset.node ?? null;
  }

  function release(event: PointerEvent): void {
    if (!pressed || event.pointerId !== pressed.pointer) return;
    if (!carried.value) return forget();
    const node = over.value;
    ignoreClick();
    settle(node === null ? undefined : node);
  }

  /** It glides from the hand to its place, which can be on the other computer now. */
  function settle(node?: string): void {
    if (!pressed) return;
    const { id, element } = pressed;
    const seen = element.getBoundingClientRect();
    forget();
    if (node !== undefined) drop(id, node);
    void nextTick(() => {
      const now = [...(map.value?.querySelectorAll<HTMLElement>("[data-chat]") ?? [])].find(
        ({ dataset }) => dataset.chat === id,
      );
      if (!now) return;
      const rest = restOf(now);
      const offset = offsetOf(now);
      offset.x.jump(seen.left - rest.x);
      offset.y.jump(seen.top - rest.y);
      glide(offset.x, 0, GLIDE.standard);
      glide(offset.y, 0, GLIDE.standard);
    });
  }

  function cancel(): void {
    if (carried.value) settle();
    else forget();
  }

  function forget(): void {
    if (pressed?.element.hasPointerCapture(pressed.pointer)) pressed.element.releasePointerCapture(pressed.pointer);
    pressed = null;
    carried.value = over.value = null;
    window.removeEventListener("pointermove", move);
    window.removeEventListener("pointerup", release);
    window.removeEventListener("pointercancel", cancel);
    window.removeEventListener("keydown", handleKey, true);
    window.removeEventListener("scroll", follow, true);
  }

  /** Letting go is also a click, which would open the menu of the chat. */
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

  onScopeDispose(forget);
  return { carried, over, press };
}
