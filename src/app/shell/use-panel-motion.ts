import { onBeforeUnmount, onMounted, watch, type Ref } from "vue";
import { motionValue } from "motion-v";
import { GLIDE, glide, isMotionOff } from "../../ui/motion";
import { PANEL_LIMITS, type PanelSide } from "./side-panel";

/** Beside the center where no panel is. The same as `--space-2`. */
const GAP = 8;
/** Without a new width for this long, the center takes the room that a drag left. */
const DRAG_REST = 120;

interface PanelState {
  element: () => HTMLElement | null | undefined;
  open: Readonly<Ref<boolean>>;
  /** Open, and beside the center instead of above it. */
  docked: Readonly<Ref<boolean>>;
  width: Readonly<Ref<number>>;
}

/**
 * Moves the side panels, and the center out of their way. A new width of the center
 * lays out the whole view, which takes several frames in a long chat. So that happens
 * once, before or after the movement, and between them things only slide:
 * the empty frame has the real edges, and the view in it keeps the smaller of the two widths.
 */
export function usePanelMotion(
  center: Readonly<Ref<HTMLElement | null>>,
  frame: Readonly<Ref<HTMLElement | null>>,
  panels: Record<PanelSide, PanelState>,
) {
  const track = (side: PanelSide) => ({
    ...panels[side],
    side,
    /** How much of the panel is in the window. */
    shown: motionValue(0),
    /** The distance of the center from the edge of the window, as the eye sees it. */
    room: motionValue(GAP),
    /** The same distance in the layout. */
    held: GAP,
    full: 0,
  });
  const left = track("left");
  const right = track("right");
  const both = [left, right];
  type Side = typeof left;

  const shownGoal = (panel: Side) => (panel.open.value ? panel.full : 0);
  const roomGoal = (panel: Side) => (panel.docked.value ? panel.full : GAP);

  let isMoving = false;
  let isDragging = false;
  let request = 0;
  let dragTimer: number | undefined;
  /** What stands in the middle or at the end of the center, and not at its start. */
  let marked: HTMLElement[] = [];

  function draw() {
    for (const { side, element, shown, full } of both) {
      const away = full - shown.get();
      element()!.style.transform = `translateX(${side === "left" ? -away : away}px)`;
    }
    frame.value!.style.left = `${left.room.get()}px`;
    frame.value!.style.right = `${right.room.get()}px`;
    if (!isMoving) return;
    center.value!.style.transform = `translateX(${left.room.get() - left.held}px)`;
    const free = left.held + right.held - left.room.get() - right.room.get();
    for (const element of marked) {
      element.style.transform = `translateX(${element.dataset.glide === "end" ? free : free / 2}px)`;
    }
  }

  function layOut() {
    center.value!.style.marginInline = `${left.held}px ${right.held}px`;
  }

  function start() {
    if (isMoving) return;
    isMoving = true;
    center.value!.classList.add("moving");
    marked = [...center.value!.querySelectorAll<HTMLElement>("[data-glide]")];
    for (const { element } of both) element()!.style.visibility = "";
  }

  /** The view takes the room that it has now. */
  function rest() {
    isMoving = false;
    for (const element of marked) element.style.transform = "";
    marked = [];
    center.value!.style.transform = "";
    center.value!.classList.remove("moving");
    for (const panel of both) {
      panel.held = panel.room.get();
      // Nothing in it is drawn or found while it is away.
      panel.element()!.style.visibility = panel.open.value ? "" : "hidden";
    }
    layOut();
    draw();
  }

  function finish() {
    cancelAnimationFrame(request);
    isMoving = false; // A jump also tells about a change.
    for (const panel of both) {
      panel.shown.jump(shownGoal(panel));
      panel.room.jump(roomGoal(panel));
    }
    rest();
  }

  const isThere = () =>
    both.every(
      (panel) =>
        Math.abs(panel.shown.get() - shownGoal(panel)) < 0.5 && Math.abs(panel.room.get() - roomGoal(panel)) < 0.5,
    );

  function follow() {
    if (!isMoving) return;
    // The spring goes on for a while after the eye sees no movement.
    if (!isDragging && isThere()) finish();
    else draw();
  }
  const listeners = both.flatMap(({ shown, room }) => [shown.on("change", follow), room.on("change", follow)]);

  function measure() {
    for (const panel of both) {
      panel.full = Math.min(panel.width.value, Math.round(window.innerWidth * PANEL_LIMITS[panel.side].share));
      panel.element()!.style.width = `${panel.full}px`;
    }
  }

  function jump() {
    measure();
    finish();
  }

  function move() {
    if (isDragging) return;
    measure();
    if (isMotionOff() || isThere()) return finish();
    start();
    let isLaidOut = true;
    for (const panel of both) {
      const held = Math.max(roomGoal(panel), panel.room.get());
      if (held !== panel.held) isLaidOut = false;
      panel.held = held;
    }
    layOut();
    draw();
    const go = () => {
      for (const panel of both) {
        glide(panel.shown, shownGoal(panel), GLIDE.standard);
        glide(panel.room, roomGoal(panel), GLIDE.standard);
      }
    };
    cancelAnimationFrame(request);
    if (isLaidOut) go();
    // After the frame with the new layout, so that its time does not come off the movement.
    else request = requestAnimationFrame(() => (request = requestAnimationFrame(go)));
  }

  /** Follows the pointer. The view comes after it, when it rests. */
  function drag(side: PanelSide, width: number) {
    const panel = side === "left" ? left : right;
    if (!isDragging && isMoving) finish();
    isDragging = true;
    start();
    panel.full = width;
    panel.element()!.style.width = `${width}px`;
    panel.shown.jump(width);
    if (panel.docked.value) panel.room.jump(width);
    window.clearTimeout(dragTimer);
    dragTimer = window.setTimeout(rest, DRAG_REST);
  }

  function drop() {
    window.clearTimeout(dragTimer);
    isDragging = false;
    rest();
  }

  watch(
    both.flatMap(({ open, docked, width }) => [open, docked, width]),
    move,
    { flush: "post" },
  );
  onMounted(() => {
    jump();
    window.addEventListener("resize", jump);
  });
  onBeforeUnmount(() => {
    window.removeEventListener("resize", jump);
    window.clearTimeout(dragTimer);
    cancelAnimationFrame(request);
    listeners.forEach((stop) => stop());
    for (const { shown, room } of both) [shown, room].forEach((value) => value.stop());
  });

  return { drag, drop };
}
