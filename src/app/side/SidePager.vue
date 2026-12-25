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

/** Without a new place for this long, a swipe has ended. */
const REST = 90;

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
/** The page that a swipe chose. It is already on its way. */
let swiped: string | null = null;
let timer: number | undefined;

const pageAt = (index: number) => track.value?.children[index] as HTMLElement | undefined;

/** Puts every page back in its place, with the chosen one in front. */
function finish() {
  if (!track.value) return;
  isGliding = false;
  place.stop();
  pages.forEach((_, i) => (pageAt(i)!.hidden = false));
  track.value.scrollLeft = indexOf(current.value) * track.value.clientWidth;
  track.value.style.scrollSnapType = "";
  settle();
}

function settle() {
  visible.value = new Set([current.value]);
  emit("settle", current.value);
}

function goTo(next: string, from: string) {
  const element = track.value;
  if (!element) return;
  window.clearTimeout(timer);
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
  element.style.scrollSnapType = "none";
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
      else if (track.value) track.value.scrollLeft = indexOf(next) * track.value.clientWidth;
    } else if (next === swiped) swiped = null;
    // With the pages of another project, there is no way between the two.
    else if (indexOf(before) >= 0) goTo(next, before);
    else if (ids !== idsBefore) {
      emit("move");
      finish();
    }
  },
  { flush: "post" },
);

/** The fingers move the pages, and the engine brings them to rest. */
function follow() {
  const element = track.value;
  if (isGliding || !element?.clientWidth) return;
  const at = Math.max(0, Math.min(pages.length - 1, element.scrollLeft / element.clientWidth));
  const nearest = pages[Math.round(at)].id;
  const isAligned = Math.abs(at - Math.round(at)) < 0.01;
  window.clearTimeout(timer);
  // The engine also tells about a place that it kept, such as after a new width.
  if (isAligned && nearest === current.value && visible.value.size === 1) return;
  emit("move");
  visible.value = new Set([pages[Math.floor(at)].id, pages[Math.min(pages.length - 1, Math.ceil(at))].id]);
  if (nearest !== current.value) {
    swiped = nearest;
    current.value = nearest;
  }
  // Fingers that rest between two pages have not decided yet.
  if (isAligned) timer = window.setTimeout(settle, REST);
}

const resizes = new ResizeObserver(() => {
  if (!isGliding && track.value) track.value.scrollLeft = indexOf(current.value) * track.value.clientWidth;
});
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
    <div ref="track" class="track" @scroll.passive="follow">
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
  overflow: auto hidden;
  overscroll-behavior-x: none;
  scroll-snap-type: x mandatory;
  scrollbar-width: none;
}

.track::-webkit-scrollbar {
  display: none;
}

.page {
  position: relative;
  container: center / inline-size;
  flex: none;
  width: 100%;
  min-width: 0;
  height: 100%;
  scroll-snap-align: start;
  scroll-snap-stop: always;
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
