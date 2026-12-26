<script setup lang="ts">
import { shallowRef, useTemplateRef, watch } from "vue";
import { GLIDE, glide } from "../../ui/motion";
import { useCssMotionValue } from "../../ui/motion-css";
import { PANEL_LIMITS, clampPanelWidth, type PanelSide } from "./side-panel";

const { side, open, width, label } = defineProps<{
  side: PanelSide;
  open: boolean;
  width: number;
  label: string;
}>();

const emit = defineEmits<{
  resize: [width: number];
  resetWidth: [];
}>();

const KEYBOARD_STEP = 16;

const panel = useTemplateRef<HTMLElement>("panel");
const resizing = shallowRef(false);

// The space and the content move at different speeds, so opening feels layered.
const space = useCssMotionValue(panel, "--space-open", open ? 1 : 0);
const reveal = useCssMotionValue(panel, "--content-open", open ? 1 : 0);

watch(
  () => open,
  (isOpen) => {
    const target = isOpen ? 1 : 0;
    glide(space, target, GLIDE.standard);
    glide(reveal, target, isOpen ? GLIDE.slow : GLIDE.quick);
  },
);

const shownWidth = useCssMotionValue(panel, "--panel-width", width);
// Another chat has another width. After a drag it is already there.
watch(
  () => width,
  (next) => {
    if (next !== shownWidth.get()) glide(shownWidth, next, GLIDE.standard);
  },
);

let drag: { startX: number; startWidth: number; width: number } | null = null;

// Moving the handle away from the window edge makes the panel wider.
const direction = () => (side === "left" ? 1 : -1);

function startDrag(event: PointerEvent) {
  if (event.button !== 0 || !panel.value) return;
  (event.currentTarget as HTMLElement).setPointerCapture(event.pointerId);
  const startWidth = panel.value.offsetWidth;
  drag = { startX: event.clientX, startWidth, width: startWidth };
  resizing.value = true;
}

function fitToWindow(next: number): number {
  return Math.min(clampPanelWidth(side, next), Math.round(window.innerWidth * PANEL_LIMITS[side].share));
}

// Writes the width straight to the element, so a drag does not re-render Vue.
function moveDrag(event: PointerEvent) {
  if (!drag) return;
  drag.width = fitToWindow(drag.startWidth + (event.clientX - drag.startX) * direction());
  shownWidth.jump(drag.width);
}

function endDrag() {
  if (!drag) return;
  if (drag.width !== drag.startWidth) emit("resize", drag.width);
  drag = null;
  resizing.value = false;
}

function resizeByKey(event: KeyboardEvent) {
  const step = { ArrowRight: KEYBOARD_STEP, ArrowLeft: -KEYBOARD_STEP }[event.key];
  if (step === undefined || !panel.value) return;
  event.preventDefault();
  emit("resize", fitToWindow(panel.value.offsetWidth + step * direction()));
}
</script>

<template>
  <aside
    ref="panel"
    class="side-panel"
    :class="[side, { closed: !open, resizing }]"
    :style="{ '--most': `${PANEL_LIMITS[side].share * 100}vw` }"
    :aria-label="label"
    :inert="!open"
  >
    <div class="content">
      <slot />
    </div>
    <div
      class="resizer"
      role="separator"
      tabindex="0"
      aria-orientation="vertical"
      :aria-label="`Resize ${label.toLowerCase()}`"
      :aria-valuenow="width"
      :aria-valuemin="PANEL_LIMITS[side].min"
      :aria-valuemax="PANEL_LIMITS[side].max"
      @pointerdown="startDrag"
      @pointermove="moveDrag"
      @lostpointercapture="endDrag"
      @dblclick="emit('resetWidth')"
      @keydown="resizeByKey"
    />
  </aside>
</template>

<style scoped>
.side-panel {
  --resolved-width: min(var(--panel-width) * 1px, var(--most));
  --closed-width: var(--space-2);
  position: relative;
  flex: none;
  width: calc(
    var(--closed-width) + (var(--resolved-width) - var(--closed-width)) * var(--space-open)
  );
}

.content {
  --hidden-offset: calc((1 - var(--content-open)) * var(--space-6));
  position: absolute;
  inset-block: 0;
  display: flex;
  flex-direction: column;
  width: var(--resolved-width);
  overflow: hidden;
  opacity: var(--content-open);
  /* Keeps a panel's own background layers inside it. */
  isolation: isolate;
}

.left .content {
  right: 0;
  transform: translateX(calc(-1 * var(--hidden-offset)));
}

.right .content {
  left: 0;
  transform: translateX(var(--hidden-offset));
}

.resizer {
  position: absolute;
  inset-block: 0;
  z-index: 1;
  width: var(--space-3);
  cursor: col-resize;
  touch-action: none;
}

.left .resizer {
  right: calc(var(--space-3) / -2);
}

.right .resizer {
  left: calc(var(--space-3) / -2);
}

/* A closed panel is only the gap. Its content must not stick out and become
   scrollable overflow of the shell. */
.closed {
  overflow: clip;
}

.closed .resizer {
  display: none;
}

.resizer::after {
  content: "";
  position: absolute;
  inset-block: var(--space-4);
  left: calc(50% - 1px);
  width: 2px;
  border-radius: 1px;
  background: var(--border-strong);
  opacity: 0;
  transition: opacity var(--duration-fast) var(--ease-out);
}

.resizer:hover::after,
.resizer:focus-visible::after,
.resizing .resizer::after {
  opacity: 1;
}

.resizer:focus-visible {
  outline: none;
}

.resizer:focus-visible::after {
  background: var(--focus-ring);
}
</style>
