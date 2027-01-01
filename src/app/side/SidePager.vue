<script setup lang="ts">
import { motionValue } from "motion-v";
import { computed, nextTick, onBeforeUnmount, onMounted, shallowRef, useId, useTemplateRef, watch } from "vue";
import { GLIDE, glide, isMotionOff } from "../../ui/motion";
import type { IconComponent } from "reicon-vue";
import { useDraggedRows } from "../use-dragged-rows";
import { MARK_LABELS, type Mark } from "./side-apps";

export interface SidePage {
  id: string;
  label: string;
  /** Says more than the label, such as the path of a file. */
  detail?: string;
  icon: IconComponent;
  mark?: Mark;
  /** It was closed, and goes as soon as it is out of sight. */
  isLeaving?: boolean;
  /** The user can give it another place among those that also can. */
  canMove?: boolean;
}

/** Pages side by side, as the spaces of a browser. A swipe or an icon goes to another one. */
const { pages } = defineProps<{ pages: readonly SidePage[] }>();
const current = defineModel<string>({ required: true });
const emit = defineEmits<{
  move: [];
  settle: [id: string];
  menu: [id: string, dot: HTMLElement];
  close: [id: string];
  alive: [ids: string[]];
  place: [id: string, side: "before" | "after", other: string];
}>();

const staying = computed(() => pages.filter(({ isLeaving }) => !isLeaving));

/** The current space and this many before it stay mounted so going back is instant. */
const KEPT_BEFORE = 3;
const KEPT_ALIVE = 1 + KEPT_BEFORE;

/** The width of an icon in the row, and the room that each side of the row keeps for its button. */
const ICON = 24;
const SIDE = 44;
const row = useTemplateRef<HTMLElement>("row");
const room = shallowRef(Infinity);
/** When not all fit, those around the current one. The list has the rest. */
const inRow = computed(() => {
  const all = staying.value;
  if (all.length <= room.value) return all;
  const index = Math.max(
    0,
    all.findIndex(({ id }) => id === current.value),
  );
  const start = Math.max(0, Math.min(all.length - room.value, index - Math.floor(room.value / 2)));
  return all.slice(start, start + room.value);
});
const hiddenMark = computed(
  () => staying.value.find((page) => page.mark && page.mark !== "working" && !inRow.value.includes(page))?.mark,
);
const rowSizes = new ResizeObserver(([{ contentRect }]) => {
  room.value = Math.max(1, Math.floor((contentRect.width - 2 * SIDE) / ICON));
});
const tooltip = ({ label, detail, mark }: SidePage) =>
  [label, detail, mark && MARK_LABELS[mark]].filter(Boolean).join(" · ");

/** Without another movement for this long, the fingers rest or have left. */
const REST = 90;

interface Swipe {
  /** Another direction, or something in the page scrolls with it. */
  isElsewhere: boolean;
  /** It has chosen its page. What still comes is only its momentum. */
  isOver: boolean;
  from: number;
  x: number;
  step: number;
}

const id = useId();
const viewport = useTemplateRef<HTMLElement>("viewport");
const track = useTemplateRef<HTMLElement>("track");
const dots = useTemplateRef<HTMLElement>("dots");
/** Those kept mounted in the DOM. */
const alive = shallowRef(new Set([current.value]));
/** Those that can be seen now. The others are hidden with content-visibility. */
const visible = shallowRef(new Set([current.value]));
let recent = [current.value];

watch(alive, (set) => emit("alive", [...set]), { immediate: true });

const indexOf = (wanted: string) => pages.findIndex(({ id }) => id === wanted);
const setTransform = (x: number) => {
  if (track.value) track.value.style.transform = x === 0 ? "" : `translateX(${x}px)`;
};
const place = motionValue(0);
place.on("change", (x) => {
  setTransform(x);
  // The spring goes on for a while after the eye sees no movement.
  if (isGliding && Math.abs(x - goal) < 0.5) finish();
});

let isGliding = false;
let goal = 0;
let moveId = 0;
let swipe: Swipe | null = null;
let timer: number | undefined;

/**
 * In the page they stand in an order that never changes, and `order` puts them side by side. An element that
 * moves in the page loses its scroll places.
 */
const inPage = computed(() => [...pages].sort((a, b) => (a.id < b.id ? -1 : 1)));
const pageAt = (index: number) => track.value?.children[inPage.value.indexOf(pages[index])] as HTMLElement | undefined;
/** Takes a page out of the row. Not with `display`, which styles all that a kept page has again on its way back. */
const skip = (index: number, isOut: boolean) => pageAt(index)!.toggleAttribute("data-skipped", isOut);
const isSkipping = () => pages.some((_, i) => pageAt(i)?.hasAttribute("data-skipped"));

/** Keeps the chosen page in front when something else moved the row, such as a new width. */
function align() {
  if (isGliding || (swipe && !swipe.isElsewhere && !swipe.isOver) || !viewport.value) return;
  const x = -indexOf(current.value) * viewport.value.clientWidth;
  place.jump(x);
  setTransform(x);
}

/** Puts every page back in its place, with the chosen one in front. */
function finish() {
  moveId++;
  if (!viewport.value) return;
  isGliding = false;
  place.stop();
  pages.forEach((_, i) => skip(i, false));
  const x = -indexOf(current.value) * viewport.value.clientWidth;
  place.jump(x);
  setTransform(x);
  settle();
}

function settle() {
  const stayingIds = new Set(staying.value.map(({ id }) => id));
  recent = [current.value, ...recent.filter((id) => id !== current.value && stayingIds.has(id))];
  alive.value = new Set(recent.slice(0, KEPT_ALIVE));
  visible.value = new Set([current.value]);
  emit("settle", current.value);
}

async function goTo(next: string, from: string, fromSwipe = false) {
  const element = viewport.value;
  if (!element) return;
  const token = ++moveId;
  if (swipe) swipe.isOver = true;
  const width = element.clientWidth;
  const to = indexOf(next);
  const before = indexOf(from);
  emit("move");
  if (isMotionOff() || width === 0 || to < 0) return finish();
  let start = place.get();
  let end = -to * width;
  if (isSkipping() || Math.abs(end - start) >= 2 * width) {
    // Those between would only flash by, so they leave the row until the end.
    pages.forEach((_, i) => skip(i, i !== to && i !== before));
    start = to > before ? 0 : -width;
    end = to > before ? -width : 0;
  }
  const needsPrepare = !fromSwipe && (!alive.value.has(next) || !visible.value.has(next));
  if (!fromSwipe && !alive.value.has(next)) {
    // Add without evicting yet so `from` stays intact during the glide.
    alive.value = new Set([...alive.value, next]);
  }
  visible.value = new Set(alive.value.has(next) ? [from, next] : [from]);
  if (Math.abs(end - start) < 0.5) return finish();
  isGliding = false;
  place.stop();
  place.jump(start);
  setTransform(start);
  goal = end;
  // Already on its way: a new width or page must not move the row while `next` is made.
  isGliding = true;
  if (needsPrepare) {
    // `next` is made or shown while `from` stands, and the row moves after it was painted.
    await nextTick();
    await new Promise<void>((resolve) => requestAnimationFrame(() => requestAnimationFrame(() => resolve())));
    if (token !== moveId || current.value !== next || !viewport.value) return;
  }
  glide(place, end, GLIDE.slow);
}

// After the pages are there, because one can come and be chosen at once.
watch(
  [current, () => pages.map(({ id }) => id).join()],
  ([next, ids], [before, idsBefore]) => {
    // A page that stays alive out of sight must not keep the keys. Not with `inert`, which styles
    // all that a page has again and held up each switch.
    const focused = document.activeElement as HTMLElement | null;
    if (next !== before && track.value?.contains(focused) && !pageAt(indexOf(next))?.contains(focused)) focused?.blur();
    if (next === before) {
      // Another one came or went, so this one has a new place.
      if (isGliding) finish();
      else {
        swipe = null;
        align();
      }
    }
    // With the pages of another project, there is no way between the two.
    else if (indexOf(before) >= 0) void goTo(next, before, Boolean(swipe?.isOver));
    else if (ids !== idsBefore) {
      emit("move");
      finish();
    }
  },
  { flush: "post" },
);

/** Whether something between the pointer and the row, such as a wide table, scrolls that way itself. */
function scrollsInside(target: EventTarget | null, step: number): boolean {
  for (let at = target as Element | null; at && at !== viewport.value; at = at.parentElement) {
    const room = at.scrollWidth - at.clientWidth;
    if (room < 1 || !/auto|scroll/.test(getComputedStyle(at).overflowX)) continue;
    if (step < 0 ? at.scrollLeft > 0 : at.scrollLeft < room - 1) return true;
  }
  return false;
}

/**
 * The fingers move the pages, one page for each swipe. Not with scroll snap: WebKit crashes
 * when pages come or go while it snaps, and the whole app then loads again.
 */
function follow(event: WheelEvent) {
  const element = viewport.value;
  const { deltaX: step, deltaY } = event;
  if (!element?.clientWidth || event.defaultPrevented || event.ctrlKey || (!step && !deltaY)) return;
  window.clearTimeout(timer);
  timer = window.setTimeout(rest, REST);
  // Momentum only gets slower, so a faster step or another direction is the next swipe.
  const isNext =
    swipe?.isOver && step !== 0 && (step * swipe.step < 0 || Math.abs(step) > 2 * Math.abs(swipe.step) + 8);
  if (!swipe || isNext) {
    const isElsewhere = Math.abs(step) <= Math.abs(deltaY) || scrollsInside(event.target, step);
    if (!isElsewhere) {
      moveId++;
      if (isGliding) {
        if (isSkipping()) finish();
        isGliding = false;
        place.stop();
      }
    }
    swipe = { isElsewhere, isOver: false, from: indexOf(current.value), x: place.get(), step };
  }
  if (swipe.isElsewhere) return;
  if (step) swipe.step = step;
  if (swipe.isOver) return;
  const { from } = swipe;
  const width = element.clientWidth;
  const [first, last] = [Math.max(0, from - 1), Math.min(pages.length - 1, from + 1)];
  swipe.x = Math.max(-last * width, Math.min(-first * width, swipe.x - step));
  const at = -swipe.x / width;
  if (at === from && visible.value.size === 1) return;
  emit("move");
  visible.value = new Set([pages[Math.floor(at)].id, pages[Math.ceil(at)].id]);
  place.jump(swipe.x);
  if (Math.abs(at - from) < 0.5) return;
  swipe.isOver = true;
  current.value = pages[at > from ? last : first].id;
}

/** A swipe that chose no other page goes back. */
function rest() {
  const isUndecided = swipe && !swipe.isElsewhere && !swipe.isOver;
  swipe = null;
  if (isUndecided && viewport.value) {
    const width = viewport.value.clientWidth;
    const index = indexOf(current.value);
    const beside = -place.get() < index * width ? index - 1 : index + 1;
    void goTo(current.value, pages[beside]?.id ?? current.value, true);
  }
}

const resizes = new ResizeObserver(align);
onMounted(() => {
  if (row.value) rowSizes.observe(row.value);
  if (viewport.value) resizes.observe(viewport.value);
  align();
  settle();
});
onBeforeUnmount(() => {
  moveId++;
  resizes.disconnect();
  rowSizes.disconnect();
  window.clearTimeout(timer);
  place.stop();
});

const { dragged, press, rearrange } = useDraggedRows(dots, {
  axis: "x",
  start: () => {},
  end: (move) => move && emit("place", move.id, move.side, move.other),
});

/** The one that it changes places with. */
function neighborOf(id: string, by: -1 | 1): SidePage | undefined {
  const index = staying.value.findIndex((page) => page.id === id);
  const other = staying.value[index + by];
  return staying.value[index]?.canMove && other?.canMove ? other : undefined;
}

async function moveBy(id: string, by: -1 | 1) {
  const other = neighborOf(id, by);
  if (!other || dragged.value) return;
  await rearrange(() => emit("place", id, by < 0 ? "before" : "after", other.id));
}

async function handleKey(event: KeyboardEvent) {
  const by = event.key === "ArrowLeft" ? -1 : event.key === "ArrowRight" ? 1 : 0;
  if (by && event.altKey && !event.shiftKey && !event.ctrlKey && !event.metaKey) {
    event.preventDefault();
    await moveBy(current.value, by);
    return focusCurrent(); // An element that moves in the page loses it.
  }
  const last = staying.value.length - 1;
  const index = staying.value.findIndex(({ id }) => id === current.value);
  const next = { ArrowLeft: index - 1, ArrowRight: index + 1, Home: 0, End: last }[event.key];
  if (next === undefined) return;
  event.preventDefault();
  current.value = staying.value[Math.max(0, Math.min(last, next))].id;
  await focusCurrent();
}

async function focusCurrent() {
  await nextTick();
  dots.value?.querySelector<HTMLElement>('[aria-selected="true"]')?.focus();
}
defineExpose({ focusCurrent, moveBy, neighborOf });
</script>

<template>
  <div class="pager">
    <div ref="viewport" class="viewport" @wheel.passive="follow">
      <div ref="track" class="track">
        <div
          v-for="page in inPage"
          :id="`${id}-${page.id}`"
          :key="page.id"
          class="page"
          :class="{ away: !visible.has(page.id) }"
          :style="{ order: pages.indexOf(page) }"
          role="tabpanel"
          :aria-label="page.label"
        >
          <slot :id="page.id" :is-visible="visible.has(page.id)" :is-alive="alive.has(page.id)" />
        </div>
      </div>
    </div>
    <div ref="row" class="row">
      <span class="side"><slot name="start" /></span>
      <!-- One page alone needs no way to another. -->
      <div
        v-show="staying.length > 1"
        ref="dots"
        class="dots"
        :class="{ dragging: dragged }"
        role="tablist"
        aria-label="Apps of the sidebar"
        @keydown="handleKey"
      >
        <button
          v-for="page in inRow"
          :key="page.id"
          type="button"
          class="dot"
          :class="{ dragged: page.id === dragged }"
          :data-row="page.canMove ? page.id : undefined"
          role="tab"
          :title="tooltip(page)"
          :aria-label="tooltip(page)"
          :aria-selected="page.id === current"
          :aria-controls="`${id}-${page.id}`"
          :tabindex="page.id === current ? 0 : -1"
          :aria-keyshortcuts="page.canMove ? 'Alt+ArrowLeft Alt+ArrowRight' : undefined"
          @pointerdown="page.canMove && press($event, page.id)"
          @click="current = page.id"
          @auxclick="$event.button === 1 && emit('close', page.id)"
          @contextmenu.prevent="emit('menu', page.id, $event.currentTarget as HTMLElement)"
        >
          <component :is="page.icon" :size="15" aria-hidden="true" />
          <span
            v-if="page.mark"
            class="mark"
            :class="page.mark"
            :data-progress="page.mark === 'working' || undefined"
          />
        </button>
      </div>
      <span class="side end"><slot name="end" :hidden-mark="hiddenMark" /></span>
    </div>
  </div>
</template>

<style scoped>
.pager {
  display: flex;
  flex-direction: column;
  height: 100%;
}

.viewport {
  flex: 1;
  min-height: 0;
  /* Not `hidden`: a hidden box can still be scrolled horizontally by scrollIntoView. */
  overflow: clip;
}

.track {
  display: flex;
  height: 100%;
  will-change: transform;
}

.page {
  /* The moved track would else be what a `position: fixed` in a page is placed in. */
  contain: layout;
  position: relative;
  flex: none;
  width: 100%;
  min-width: 0;
  height: 100%;
  overflow: hidden;
}

.page[data-skipped] {
  position: absolute;
  inset: 0;
}

/* A kept space is not laid out or painted, and keeps its scroll places. */
.away {
  content-visibility: hidden;
  visibility: hidden;
}

/* As high as the buttons at the bottom of the left sidebar. */
.row {
  display: flex;
  flex: none;
  align-items: center;
  height: var(--control-size);
  padding-inline: var(--space-2);
}

/* As wide as each other, so that the icons stand in the middle. */
.side {
  display: flex;
  flex: 1 0 28px;
}

.end {
  justify-content: end;
}

.dots {
  display: flex;
  min-width: 0;
  height: 100%;
}

.dot {
  position: relative;
  display: grid;
  flex: none;
  place-items: center;
  width: 24px;
  height: 100%;
  padding: 0;
  border: 0;
  outline: none;
  background: none;
  color: var(--text-tertiary);
  transition: color var(--duration-fast) var(--ease-out);
}

.dot:hover {
  color: var(--text-secondary);
}

.dot[aria-selected="true"] {
  color: var(--text-primary);
}

/* It passes over the others, so nothing may show through. */
.dot.dragged {
  z-index: 1;
  align-self: center;
  height: 24px;
  border-radius: var(--radius-small);
  background: var(--bg-raised);
  color: var(--text-primary);
}

.dots.dragging,
.dots.dragging * {
  cursor: grabbing;
}

/* The pointer passes over the others without choosing them. */
.dots.dragging .dot {
  pointer-events: none;
}

.dot:focus-visible {
  border-radius: var(--radius-small);
  background: var(--bg-selected);
}

.dot .mark {
  position: absolute;
  top: calc(50% - 11px);
  right: 2px;
  width: 5px;
  height: 5px;
}
</style>
<style scoped src="./marks.css"></style>
