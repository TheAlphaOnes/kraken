<script setup lang="ts">
import { provide, shallowRef, useTemplateRef } from "vue";
import { useCover } from "../../ui/covers";
import { PANEL_HOST, type PanelHost } from "../../ui/panel-host";
import { PANEL_LIMITS, clampPanelWidth, type PanelSide } from "./side-panel";

/** `use-panel-motion.ts` gives it its width and its place. */
const { side, open, floating, width, label, host } = defineProps<{
  side: PanelSide;
  open: boolean;
  /** Above the center instead of beside it. */
  floating: boolean;
  width: number;
  label: string;
  host: PanelHost;
}>();

const emit = defineEmits<{
  /** While the pointer moves. */
  drag: [width: number];
  drop: [];
  resize: [width: number];
  resetWidth: [];
}>();

const KEYBOARD_STEP = 16;

const panel = useTemplateRef<HTMLElement>("panel");
defineExpose({ element: panel });
provide(PANEL_HOST, host);
useCover(panel);
const resizing = shallowRef(false);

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

function moveDrag(event: PointerEvent) {
  if (!drag) return;
  drag.width = fitToWindow(drag.startWidth + (event.clientX - drag.startX) * direction());
  emit("drag", drag.width);
}

function endDrag() {
  if (!drag) return;
  // First, so that it is already there when the new width comes back.
  emit("drop");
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
  <aside ref="panel" class="side-panel" :class="[side, { floating, resizing }]" :aria-label="label" :inert="!open">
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
/* Opaque, because it slides over the center. */
.side-panel {
  position: absolute;
  inset-block: 0;
  z-index: 25;
  padding-block: var(--space-2);
  background: var(--bg-root);
  will-change: transform;
}

.left {
  left: 0;
}

.right {
  right: 0;
}

.floating {
  box-shadow: var(--shadow-overlay);
}

.floating.left {
  border-radius: 0 var(--radius-large) var(--radius-large) 0;
}

.floating.right {
  border-radius: var(--radius-large) 0 0 var(--radius-large);
}

.content {
  display: flex;
  flex-direction: column;
  height: 100%;
  overflow: hidden;
  /* What changes in it lays out nothing else, and its own background layers stay in it. */
  contain: strict;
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
