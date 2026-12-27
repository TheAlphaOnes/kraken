<script setup lang="ts">
import { motionValue } from "motion-v";
import { computed, nextTick, onBeforeUnmount, onMounted, shallowRef, useId, useTemplateRef, watch } from "vue";
import { GLIDE, glide, isMotionOff } from "../../ui/motion";
import type { IconComponent } from "reicon-vue";

export interface SidePage {
  id: string;
  label: string;
  icon: IconComponent;
  /** It was closed, and goes as soon as it is out of sight. */
  isLeaving?: boolean;
}

/** Pages side by side, as the spaces of a browser. A swipe or a dot goes to another one. */
const { pages } = defineProps<{ pages: readonly SidePage[] }>();
const current = defineModel<string>({ required: true });
const emit = defineEmits<{ move: []; settle: [id: string]; menu: [id: string, dot: HTMLElement] }>();

const staying = computed(() => pages.filter(({ isLeaving }) => !isLeaving));

/** Without another movement for this long, the fingers rest or have left. */
const REST = 90;

interface Swipe {
  /** Another direction, or something in the page scrolls with it. */
  isElsewhere: boolean;
  /** It has chosen its page. What still comes is only its momentum. */
  isOver: boolean;
  from: number;
  left: number;
  step: number;
}

const id = useId();
const track = useTemplateRef<HTMLElement>("track");
const dots = useTemplateRef<HTMLElement>("dots");
/** Those that can be seen now. The others need no content. */
const visible = shallowRef(new Set([current.value]));

const indexOf = (wanted: string) => pages.findIndex(({ id }) => id === wanted);
const place = motionValue(0);
place.on("change", (left) => {
  if (!isGliding || !track.value) return;
  track.value.scrollLeft = left;
  // The spring goes on for a while after the eye sees no movement.
  if (Math.abs(left - goal) < 0.5) finish();
});

let isGliding = false;
let goal = 0;
let swipe: Swipe | null = null;
let timer: number | undefined;

const pageAt = (index: number) => track.value?.children[index] as HTMLElement | undefined;

/** Keeps the chosen page in front when something else moved the row, such as a new width. */
function align() {
  if (isGliding || (swipe && !swipe.isElsewhere && !swipe.isOver) || !track.value) return;
  track.value.scrollLeft = indexOf(current.value) * track.value.clientWidth;
}

/** Puts every page back in its place, with the chosen one in front. */
function finish() {
  if (!track.value) return;
  isGliding = false;
  place.stop();
  pages.forEach((_, i) => (pageAt(i)!.hidden = false));
  track.value.scrollLeft = indexOf(current.value) * track.value.clientWidth;
  settle();
}

function settle() {
  visible.value = new Set([current.value]);
  emit("settle", current.value);
}

function goTo(next: string, from: string) {
  const element = track.value;
  if (!element) return;
  if (swipe) swipe.isOver = true;
  const width = element.clientWidth;
  const to = indexOf(next);
  emit("move");
  if (isMotionOff() || width === 0) return finish();
  let start = element.scrollLeft;
  let end = to * width;
  const wasSkipping = pages.some((_, i) => pageAt(i)!.hidden);
  if (wasSkipping || Math.abs(end - start) >= 2 * width) {
    // Those between would only flash by, so they leave the row until the end.
    const before = indexOf(from);
    pages.forEach((_, i) => (pageAt(i)!.hidden = i !== to && i !== before));
    start = to > before ? 0 : width;
    end = width - start;
  }
  visible.value = new Set([from, next]);
  if (Math.abs(end - start) < 0.5) return finish();
  goal = end;
  isGliding = true;
  element.scrollLeft = start;
  place.jump(start);
  glide(place, end, GLIDE.slow);
}

// After the pages are there, because one can come and be chosen at once.
watch(
  [current, () => pages.map(({ id }) => id).join()],
  ([next, ids], [before, idsBefore]) => {
    if (next === before) {
      // Another one came or went, so this one has a new place.
      if (isGliding) finish();
      else {
        swipe = null;
        align();
      }
    }
    // With the pages of another project, there is no way between the two.
    else if (indexOf(before) >= 0) goTo(next, before);
    else if (ids !== idsBefore) {
      emit("move");
      finish();
    }
  },
  { flush: "post" },
);

/** Whether something between the pointer and the row, such as a wide table, scrolls that way itself. */
function scrollsInside(target: EventTarget | null, step: number): boolean {
  for (let at = target as Element | null; at && at !== track.value; at = at.parentElement) {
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
  const element = track.value;
  const { deltaX: step, deltaY } = event;
  if (!element?.clientWidth || event.defaultPrevented || event.ctrlKey || (!step && !deltaY)) return;
  window.clearTimeout(timer);
  timer = window.setTimeout(rest, REST);
  // Momentum only gets slower, so a faster step or another direction is the next swipe.
  const isNext =
    swipe?.isOver && step !== 0 && (step * swipe.step < 0 || Math.abs(step) > 2 * Math.abs(swipe.step) + 8);
  if (!swipe || isNext) {
    const isElsewhere = Math.abs(step) <= Math.abs(deltaY) || scrollsInside(event.target, step);
    if (!isElsewhere && isGliding) {
      if (pages.some((_, i) => pageAt(i)!.hidden)) finish();
      isGliding = false;
      place.stop();
    }
    swipe = { isElsewhere, isOver: false, from: indexOf(current.value), left: element.scrollLeft, step };
  }
  if (swipe.isElsewhere) return;
  if (step) swipe.step = step;
  if (swipe.isOver) return;
  const { from } = swipe;
  const width = element.clientWidth;
  const [first, last] = [Math.max(0, from - 1), Math.min(pages.length - 1, from + 1)];
  swipe.left = Math.max(first * width, Math.min(last * width, swipe.left + step));
  const at = swipe.left / width;
  if (at === from && visible.value.size === 1) return;
  emit("move");
  visible.value = new Set([pages[Math.floor(at)].id, pages[Math.ceil(at)].id]);
  element.scrollLeft = swipe.left;
  if (Math.abs(at - from) < 0.5) return;
  swipe.isOver = true;
  current.value = pages[at > from ? last : first].id;
}

/** A swipe that chose no other page goes back. */
function rest() {
  const isUndecided = swipe && !swipe.isElsewhere && !swipe.isOver;
  swipe = null;
  if (isUndecided && track.value) {
    const { scrollLeft, clientWidth } = track.value;
    const index = indexOf(current.value);
    const beside = scrollLeft < index * clientWidth ? index - 1 : index + 1;
    goTo(current.value, pages[beside]?.id ?? current.value);
  }
}

const resizes = new ResizeObserver(align);
onMounted(() => {
  if (track.value) resizes.observe(track.value);
  settle();
});
onBeforeUnmount(() => {
  resizes.disconnect();
  window.clearTimeout(timer);
  place.stop();
});

async function handleKey(event: KeyboardEvent) {
  const last = staying.value.length - 1;
  const index = staying.value.findIndex(({ id }) => id === current.value);
  const next = { ArrowLeft: index - 1, ArrowRight: index + 1, Home: 0, End: last }[event.key];
  if (next === undefined) return;
  event.preventDefault();
  current.value = staying.value[Math.max(0, Math.min(last, next))].id;
  await nextTick();
  dots.value?.querySelector<HTMLElement>('[aria-selected="true"]')?.focus();
}
</script>

<template>
  <div class="pager">
    <div ref="track" class="track" @wheel.passive="follow" @scroll.passive="align">
      <div
        v-for="page in pages"
        :id="`${id}-${page.id}`"
        :key="page.id"
        class="page"
        :class="{ away: !visible.has(page.id) }"
        role="tabpanel"
        :aria-label="page.label"
        :inert="page.id !== current"
      >
        <slot :id="page.id" :is-visible="visible.has(page.id)" />
      </div>
    </div>
    <div class="row">
      <span class="side"><slot name="start" /></span>
      <!-- One page alone needs no way to another. -->
      <div
        v-show="staying.length > 1"
        ref="dots"
        class="dots"
        role="tablist"
        aria-label="Apps of the sidebar"
        @keydown="handleKey"
      >
        <button
          v-for="page in staying"
          :key="page.id"
          type="button"
          class="dot"
          role="tab"
          :title="page.label"
          :aria-label="page.label"
          :aria-selected="page.id === current"
          :aria-controls="`${id}-${page.id}`"
          :tabindex="page.id === current ? 0 : -1"
          @click="current = page.id"
          @contextmenu.prevent="emit('menu', page.id, $event.currentTarget as HTMLElement)"
        >
          <component :is="page.icon" class="icon" :size="16" aria-hidden="true" />
        </button>
      </div>
      <span class="side end"><slot name="end" /></span>
    </div>
  </div>
</template>

<style scoped>
.pager {
  display: flex;
  flex-direction: column;
  height: 100%;
}

.track {
  display: flex;
  flex: 1;
  min-height: 0;
  overflow: hidden;
}

.page {
  position: relative;
  flex: none;
  width: 100%;
  min-width: 0;
  height: 100%;
  overflow: hidden;
}

.page[hidden] {
  display: none;
}

.away {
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

/* As wide as each other, so that the dots stand in the middle. */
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
  flex: 0 1 auto;
  place-items: center;
  width: 20px;
  min-width: 8px;
  height: 100%;
  padding: 0;
  border: 0;
  outline: none;
  background: none;
  color: var(--text-tertiary);
  transition:
    width var(--duration-fast) var(--ease-out),
    color var(--duration-fast) var(--ease-out);
}

.dot::before {
  content: "";
  position: absolute;
  width: 5px;
  height: 5px;
  border-radius: 50%;
  background: currentColor;
  opacity: 0.6;
}

.icon {
  opacity: 0;
  transform: scale(0.4);
}

.dot::before,
.icon {
  transition:
    opacity var(--duration-fast) var(--ease-out),
    transform var(--duration-fast) var(--ease-out);
}

/* The chosen one is its icon, and so is the one that the user is about to choose. */
.dot:is([aria-selected="true"], :hover, :focus-visible)::before {
  opacity: 0;
  transform: scale(2);
}

.dot:is([aria-selected="true"], :hover, :focus-visible) .icon {
  opacity: 1;
  transform: none;
}

.dot[aria-selected="true"] {
  flex-shrink: 0;
  width: 28px;
  color: var(--text-primary);
}

.dot:focus-visible {
  border-radius: var(--radius-small);
  background: var(--bg-selected);
}
</style>
