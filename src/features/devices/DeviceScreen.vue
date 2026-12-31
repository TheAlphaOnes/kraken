<script setup lang="ts">
import { computed, onBeforeUnmount, shallowRef, useTemplateRef, watch } from "vue";
import { ArrowLeft, ArrowsRotate, Grid, Home, Lock } from "reicon-vue";
import Button from "../../ui/Button.vue";
import IconButton from "../../ui/IconButton.vue";
import type { Button as DeviceButton, Device, Say } from "./api";
import { useDevicesStore } from "./devices-store";
import { clamp01, hubPoint } from "./geometry";
import { usageOf } from "./keys";

/** The live picture of one simulator, with the touches and keys that go back to it. */
const { device, isVisible = true } = defineProps<{ device: Device; isVisible?: boolean }>();
const emit = defineEmits<{ close: [] }>();

const store = useDevicesStore();
const screen = useTemplateRef<HTMLElement>("screen");
const isInside = shallowRef(false);

const geometry = computed(() => store.geometry);
const picture = computed(() => store.picture);
const problem = computed(() => store.screenProblem);
const inputProblem = computed(() => store.inputProblem);
const isReady = computed(() => store.isReady);

const pictureStyle = computed(() => {
  const shown = geometry.value;
  if (!shown) return {};
  const sideways = Math.abs(shown.rotation) === 90;
  return {
    transform: `translate(-50%, -50%) rotate(${shown.rotation}deg)`,
    width: sideways ? `${(shown.height / shown.width) * 100}%` : "100%",
    height: sideways ? `${(shown.width / shown.height) * 100}%` : "100%",
  };
});

const isLandscape = computed(() => {
  const orientation = store.config?.orientation;
  return orientation === "landscape_left" || orientation === "landscape_right";
});

let activePointer: number | null = null;
let lastPoint: { x: number; y: number } | null = null;
const heldKeys = new Set<number>();

let isWatching = false;
watch(
  () => isVisible,
  (visible) => {
    if (visible === isWatching) return;
    isWatching = visible;
    store.setWatching(visible);
  },
  { immediate: true },
);

function send(say: Say) {
  void store.send(say).catch(() => {});
}

function retry() {
  store.retry();
}

function pictureLoaded() {
  store.pictureLoaded();
}

/** A place in the picture, as the frame of the hub holds it. */
function pointOf(event: PointerEvent) {
  const box = screen.value?.getBoundingClientRect();
  const shown = geometry.value;
  if (!box || !shown || box.width === 0 || box.height === 0) return null;
  const x = clamp01((event.clientX - box.left) / box.width);
  const y = clamp01((event.clientY - box.top) / box.height);
  return hubPoint(x, y, shown.inputOrientation);
}

function pointerDown(event: PointerEvent) {
  if (event.pointerType === "mouse" && event.button !== 0) return;
  if (activePointer !== null || !isReady.value) return;
  const point = pointOf(event);
  if (!point) return;
  event.preventDefault();
  activePointer = event.pointerId;
  lastPoint = point;
  screen.value?.focus({ preventScroll: true });
  screen.value?.setPointerCapture(event.pointerId);
  send({ kind: "touch", phase: "begin", ...point });
}

function pointerMove(event: PointerEvent) {
  if (activePointer !== event.pointerId) return;
  const point = pointOf(event);
  if (!point) return;
  event.preventDefault();
  lastPoint = point;
  send({ kind: "touch", phase: "move", ...point });
}

function pointerEnd(event: PointerEvent) {
  if (activePointer !== event.pointerId) return;
  const point = pointOf(event) ?? lastPoint;
  activePointer = null;
  lastPoint = null;
  if (screen.value?.hasPointerCapture(event.pointerId)) screen.value.releasePointerCapture(event.pointerId);
  if (point) send({ kind: "touch", phase: "end", ...point });
}

function pointerCancel(event: PointerEvent) {
  if (activePointer !== event.pointerId) return;
  const point = lastPoint;
  activePointer = null;
  lastPoint = null;
  if (point) send({ kind: "touch", phase: "end", ...point });
}

function releaseHeldKeys() {
  for (const usage of heldKeys) send({ kind: "key", down: false, usage });
  heldKeys.clear();
}

function blurScreen() {
  isInside.value = false;
  releaseHeldKeys();
}

function keyEvent(event: KeyboardEvent) {
  if (event.type === "keydown" && event.code === "Escape") {
    event.preventDefault();
    event.stopPropagation();
    screen.value?.blur();
    return;
  }
  const usage = usageOf(event.code);
  if (usage === undefined) return;
  event.preventDefault();
  event.stopPropagation();
  if (event.type === "keydown") {
    heldKeys.add(usage);
    send({ kind: "key", down: true, usage });
  } else {
    heldKeys.delete(usage);
    send({ kind: "key", down: false, usage });
  }
}

function press(button: DeviceButton) {
  send({ kind: "button", button });
}

function rotate() {
  send({ kind: "turn", orientation: isLandscape.value ? "portrait" : "landscape_left" });
}

onBeforeUnmount(() => {
  releaseHeldKeys();
  if (isWatching) {
    isWatching = false;
    store.setWatching(false);
  }
});
</script>

<template>
  <section class="device" :aria-label="device.name">
    <header class="bar" data-tauri-drag-region>
      <IconButton small :icon="ArrowLeft" label="All simulators" @click="emit('close')" />
      <h2 class="name">{{ device.name }}</h2>
    </header>
    <div v-if="problem" class="room">
      <div class="failed">
        <p class="problem" role="alert">{{ problem }}</p>
        <Button @click="retry">Try again</Button>
      </div>
    </div>
    <template v-else>
      <div class="room">
        <div
          v-if="picture && geometry"
          class="stage"
          :style="{ '--width': geometry.width, '--height': geometry.height }"
        >
          <div class="phone" :class="{ sideways: isLandscape }">
            <div
              ref="screen"
              class="screen"
              tabindex="0"
              role="application"
              :aria-label="`${device.name} screen. Escape leaves it.`"
              @focus="isInside = true"
              @blur="blurScreen"
              @pointerdown="pointerDown"
              @pointermove="pointerMove"
              @pointerup="pointerEnd"
              @pointercancel="pointerCancel"
              @lostpointercapture="pointerCancel"
              @contextmenu.prevent
              @keydown="keyEvent"
              @keyup="keyEvent"
            >
              <img class="picture" :src="picture" alt="" draggable="false" :style="pictureStyle" @load="pictureLoaded" />
            </div>
          </div>
          <div class="controls" role="toolbar" aria-label="Simulator controls">
            <IconButton :icon="Home" label="Home" :disabled="!isReady" @mousedown.prevent @click="press('home')" />
            <IconButton :icon="Lock" label="Lock" :disabled="!isReady" @mousedown.prevent @click="press('lock')" />
            <IconButton
              :icon="Grid"
              label="App switcher"
              :disabled="!isReady"
              @mousedown.prevent
              @click="press('app_switcher')"
            />
            <IconButton
              :icon="ArrowsRotate"
              :label="isLandscape ? 'Rotate upright' : 'Rotate to landscape'"
              :disabled="!isReady"
              @mousedown.prevent
              @click="rotate"
            />
          </div>
        </div>
        <p v-else class="waiting" role="status">Connecting to the simulator…</p>
      </div>
      <p v-if="inputProblem" class="problem" role="alert">{{ inputProblem }}</p>
      <p v-if="picture && geometry" class="hint">
        {{ isInside ? "Your keys go to the simulator. Esc takes them back." : "Click the screen to tap and type." }}
      </p>
    </template>
  </section>
</template>

<style scoped>
.device {
  display: flex;
  flex-direction: column;
  width: 100%;
  height: 100%;
  min-width: 0;
}

.bar {
  display: flex;
  flex: none;
  align-items: center;
  gap: var(--space-1);
  height: var(--header-height);
  padding-inline: var(--space-2);
  font-size: var(--text-small);
}

.name {
  flex: 1;
  min-width: 0;
  margin: 0;
  overflow: hidden;
  font-size: inherit;
  font-weight: 600;
  text-overflow: ellipsis;
  white-space: nowrap;
  pointer-events: none;
}

.room {
  --bezel: 9px;
  --gap: var(--space-2);
  --rail: var(--control-size);
  container: room / size;
  display: grid;
  flex: 1;
  place-items: center;
  min-height: 0;
  margin: var(--space-2) var(--space-3);
}

.stage {
  --screen-w: min(
    calc(100cqw - 2 * (var(--rail) + var(--gap)) - 2 * var(--bezel)),
    calc((100cqh - 2 * var(--bezel)) * var(--width) / var(--height))
  );
  --screen-h: calc(var(--screen-w) * var(--height) / var(--width));
  --corner: calc(min(var(--screen-w), var(--screen-h)) * 0.14);
  display: flex;
  align-items: center;
  gap: var(--gap);
}

/* As wide as the rail, so that the phone stands in the middle of the room. */
.stage::before {
  content: "";
  flex: none;
  width: var(--rail);
}

/* The body of the phone around the screen: bezel, rounded corners and its buttons. */
.phone {
  position: relative;
  flex: none;
  padding: var(--bezel);
  border-radius: calc(var(--corner) + var(--bezel));
  background: var(--bg-panel);
  box-shadow:
    0 0 0 1px var(--border-strong),
    var(--shadow-panel);
}

.phone::before,
.phone::after {
  content: "";
  position: absolute;
  width: 3px;
  border-radius: 2px;
  background: var(--border-strong);
}

/* Volume on the left and the power button on the right. In landscape they lie along the top and bottom. */
.phone::before {
  top: 22%;
  left: -2px;
  height: 16%;
}

.phone::after {
  top: 28%;
  right: -2px;
  height: 12%;
}

.phone.sideways::before {
  top: -2px;
  left: 22%;
  width: 16%;
  height: 3px;
}

.phone.sideways::after {
  top: auto;
  right: auto;
  bottom: -2px;
  left: 28%;
  width: 12%;
  height: 3px;
}

.screen {
  position: relative;
  width: var(--screen-w);
  aspect-ratio: var(--width) / var(--height);
  border-radius: var(--corner);
  background: var(--bg-panel);
  outline: 2px solid transparent;
  outline-offset: 2px;
  overflow: hidden;
  touch-action: none;
  user-select: none;
}

.screen:focus {
  outline-color: var(--focus-ring);
}

/* Beside the phone, in the room that it leaves on either side. */
.controls {
  display: flex;
  flex: none;
  flex-direction: column;
  align-items: center;
  gap: var(--space-1);
  width: var(--rail);
}

.picture {
  position: absolute;
  top: 50%;
  left: 50%;
  display: block;
  max-width: none;
  pointer-events: none;
  user-select: none;
}

.waiting {
  align-self: center;
  margin: 0;
  color: var(--text-tertiary);
  font-size: var(--text-small);
}

.failed {
  display: grid;
  gap: var(--space-3);
  justify-items: center;
  max-width: 280px;
  text-align: center;
}

.problem {
  margin: 0;
  padding: 0 var(--space-4);
  color: var(--text-danger);
  font-size: var(--text-small);
  text-align: center;
}

.hint {
  flex: none;
  margin: 0;
  padding: var(--space-2) var(--space-3) var(--space-3);
  color: var(--text-tertiary);
  font-size: var(--text-small);
  text-align: center;
}
</style>
