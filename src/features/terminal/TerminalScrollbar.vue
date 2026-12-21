<script setup lang="ts">
import { computed, onBeforeUnmount, shallowRef, useTemplateRef, watch } from "vue";

const { total, offset, visible } = defineProps<{
  /** All of these are rows. */
  total: number;
  offset: number;
  visible: number;
}>();

const emit = defineEmits<{ scrollTo: [row: number] }>();

const MIN_THUMB = 28;
const SHOWN_AFTER_SCROLL = 700;

const track = useTemplateRef<HTMLElement>("track");
const grabbedAt = shallowRef<number | null>(null);
const hidden = computed(() => total - visible);
const position = computed(() => (hidden.value > 0 ? offset / hidden.value : 1));

const isScrolling = shallowRef(false);
let timer: number | undefined;
// New output moves the end as well. Only scrolling changes the distance to it.
watch(
  () => hidden.value - offset,
  () => {
    window.clearTimeout(timer);
    isScrolling.value = true;
    timer = window.setTimeout(() => (isScrolling.value = false), SHOWN_AFTER_SCROLL);
  },
);
onBeforeUnmount(() => window.clearTimeout(timer));

function thumbHeight(): number {
  return Math.max(MIN_THUMB, ((track.value?.clientHeight ?? 0) * visible) / total);
}

function grab(event: PointerEvent): void {
  const bounds = track.value?.getBoundingClientRect();
  if (!bounds || event.button !== 0) return;
  event.preventDefault();
  (event.currentTarget as HTMLElement).setPointerCapture(event.pointerId);
  const height = thumbHeight();
  const top = position.value * (bounds.height - height);
  const at = event.clientY - bounds.top;
  // A press beside the thumb moves its middle there.
  grabbedAt.value = at >= top && at <= top + height ? at - top : height / 2;
  drag(event);
}

function drag(event: PointerEvent): void {
  const bounds = track.value?.getBoundingClientRect();
  if (!bounds || grabbedAt.value === null) return;
  const room = bounds.height - thumbHeight();
  const share = (event.clientY - bounds.top - grabbedAt.value) / room;
  emit("scrollTo", Math.round(Math.min(1, Math.max(0, share)) * hidden.value));
}
</script>

<template>
  <!-- The same scrolling works with the wheel and in the terminal itself. -->
  <div
    v-show="hidden > 0"
    ref="track"
    class="track"
    :class="{ shown: isScrolling || grabbedAt !== null }"
    aria-hidden="true"
    @pointerdown="grab"
    @pointermove="drag"
    @lostpointercapture="grabbedAt = null"
  >
    <div
      class="thumb"
      :style="{
        '--size': `max(${MIN_THUMB}px, ${(100 * visible) / total}%)`,
        '--position': position,
      }"
    />
  </div>
</template>

<style scoped>
.track {
  position: absolute;
  inset-block: 0;
  right: calc(-1 * var(--space-3));
  width: var(--space-3);
}

.thumb {
  position: absolute;
  top: calc(var(--position) * (100% - var(--size)));
  right: 2px;
  width: 4px;
  height: var(--size);
  border-radius: 2px;
  background: var(--border-strong);
  opacity: 0;
  transition: opacity var(--duration-fast) var(--ease-out);
}

.track:hover .thumb,
.shown .thumb {
  opacity: 1;
}
</style>
