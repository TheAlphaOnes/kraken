<script setup lang="ts">
import { computed, onBeforeUnmount, shallowRef, useTemplateRef, watch } from "vue";
import { ArrowLeft, Camera, CaretLeft, Check, Grid, Home, Lock, PhoneRotate } from "reicon-vue";
import { hasMainModifier } from "../../lib/platform";
import Button from "../../ui/Button.vue";
import IconButton from "../../ui/IconButton.vue";
import type { Button as DeviceButton, Device, Say } from "./api";
import { useDevicesStore } from "./devices-store";
import { clamp01, hubPoint } from "./geometry";
import { isAndroidChar, keycodeOf, metaOf, usageOf } from "./keys";

/** The live picture of one simulator or emulator, with the touches and keys that go back to it. */
const { device, isVisible = true } = defineProps<{ device: Device; isVisible?: boolean }>();
const emit = defineEmits<{
  close: [];
  /** A picture of the screen, for the message box. */
  picture: [file: File];
}>();

const store = useDevicesStore();
const screen = useTemplateRef<HTMLElement>("screen");
const isInside = shallowRef(false);

const geometry = computed(() => store.geometry);
const picture = computed(() => store.picture);
const hasPicture = computed(() => picture.value !== null || store.canvas !== null);
const isAndroid = computed(() => device.platform === "android");
const noun = computed(() => (isAndroid.value ? "emulator" : "simulator"));
const problem = computed(() => store.screenProblem);
/** Why the last paste or picture did not work. */
const actionProblem = shallowRef<string | null>(null);
const inputProblem = computed(() => store.inputProblem ?? actionProblem.value);
const isTablet = computed(() => /iPad|Tablet/i.test(`${device.name} ${device.model ?? ""}`));
const isReady = computed(() => store.isReady);

/** A name that the user gave says nothing about the kind of device. */
const kind = computed(() => [device.model !== device.name && device.model, device.system].filter(Boolean).join(" · "));

/** The shape of the screen. Before the first picture that of a usual device, so that nothing jumps when it comes. */
const shape = computed(
  () => geometry.value ?? (isTablet.value ? { width: 3, height: 4 } : { width: 402, height: 874 }),
);

/** Where the user touches, as a share of the screen. */
const touched = shallowRef<Place | null>(null);

/** For how long the button says that the picture is in the message. */
const ADDED_TIME = 1600;
const isAdded = shallowRef(false);
let addedTimer: number | undefined;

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

/** Less than this, in pixels of the window, would be a tap to iOS and not a drag. */
const WHEEL_SLOP = 8;
/** Without a wheel event for this long, the finger lifts. */
const WHEEL_END = 120;
/** How far from the edges a drag of the wheel begins, so that it has room to go on. */
const WHEEL_MARGIN = 0.15;
/** Places are shares of the upright screen. */
interface Place {
  x: number;
  y: number;
}
/** Where the finger of the wheel is, while it is down, and where the pointer is. */
let finger: Place | null = null;
let pointer: Place = { x: 0.5, y: 0.5 };
/** What the wheel moved since the last frame, in pixels of the window. */
let scrolled = { x: 0, y: 0 };
let frame = 0;
let wheelTimer: number | undefined;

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

// The store decodes into this canvas also while nobody looks, so it moves here and nothing is decoded twice.
watch(
  () => [store.canvas, screen.value, isVisible] as const,
  ([canvas, surface, visible]) => {
    if (canvas && surface && visible && canvas.parentElement !== surface) surface.replaceChildren(canvas);
  },
  { flush: "post" },
);

function retry() {
  store.retry();
}

function pictureLoaded() {
  store.pictureLoaded();
}

function placeOf(event: MouseEvent): Place | null {
  const box = screen.value?.getBoundingClientRect();
  if (!box || box.width === 0 || box.height === 0) return null;
  return { x: clamp01((event.clientX - box.left) / box.width), y: clamp01((event.clientY - box.top) / box.height) };
}

/** A place in the picture, as the frame of the hub holds it. */
function pointOf(event: PointerEvent) {
  const place = placeOf(event);
  const shown = geometry.value;
  return place && shown ? hubPoint(place.x, place.y, shown.inputOrientation) : null;
}

function touch(phase: "begin" | "move" | "end", { x, y }: Place) {
  const shown = geometry.value;
  if (shown) send({ kind: "touch", phase, ...hubPoint(x, y, shown.inputOrientation) });
}

/** One move of the finger for each frame of the window. */
function follow() {
  frame = 0;
  const box = screen.value?.getBoundingClientRect();
  if (!box || (!finger && Math.hypot(scrolled.x, scrolled.y) < WHEEL_SLOP)) return;
  const inside = (value: number) => Math.min(1 - WHEEL_MARGIN, Math.max(WHEEL_MARGIN, value));
  const start = () => ({ x: inside(pointer.x), y: inside(pointer.y) });
  // The content follows the deltas, so the finger goes the other way.
  const moved = (from: Place) => ({ x: from.x - scrolled.x / box.width, y: from.y - scrolled.y / box.height });
  if (!finger) touch("begin", (finger = start()));
  let next = moved(finger);
  if (next.x < 0 || next.x > 1 || next.y < 0 || next.y > 1) {
    touch("end", finger);
    touch("begin", (finger = start()));
    next = moved(finger);
  }
  scrolled = { x: 0, y: 0 };
  finger = { x: clamp01(next.x), y: clamp01(next.y) };
  touch("move", finger);
}

function endWheel() {
  window.clearTimeout(wheelTimer);
  if (frame) {
    cancelAnimationFrame(frame);
    follow();
  }
  if (finger) touch("end", finger);
  finger = null;
  scrolled = { x: 0, y: 0 };
}

function wheel(event: WheelEvent) {
  const place = placeOf(event);
  if (!place || !isReady.value || activePointer !== null) return;
  // Also tells the spaces of the sidebar that this swipe is not theirs.
  event.preventDefault();
  const unit = event.deltaMode === WheelEvent.DOM_DELTA_LINE ? 16 : 1;
  pointer = place;
  scrolled = { x: scrolled.x + event.deltaX * unit, y: scrolled.y + event.deltaY * unit };
  frame ||= requestAnimationFrame(follow);
  window.clearTimeout(wheelTimer);
  wheelTimer = window.setTimeout(endWheel, WHEEL_END);
}

/** The text of the Mac's clipboard, typed into the simulator. */
async function paste(event: ClipboardEvent) {
  const text = event.clipboardData?.getData("text/plain");
  if (!isReady.value) return;
  actionProblem.value = text ? null : "The clipboard has no text to type.";
  if (!text) return;
  try {
    await store.typeText(text);
  } catch (reason) {
    actionProblem.value = reason instanceof Error ? reason.message : String(reason);
  }
}

async function takePicture() {
  actionProblem.value = null;
  try {
    emit("picture", await store.photo());
    isAdded.value = true;
    window.clearTimeout(addedTimer);
    addedTimer = window.setTimeout(() => (isAdded.value = false), ADDED_TIME);
  } catch (reason) {
    actionProblem.value = reason instanceof Error ? reason.message : String(reason);
  }
}

function pointerDown(event: PointerEvent) {
  if (event.pointerType === "mouse" && event.button !== 0) return;
  if (activePointer !== null || !isReady.value) return;
  const point = pointOf(event);
  if (!point) return;
  event.preventDefault();
  endWheel();
  actionProblem.value = null;
  activePointer = event.pointerId;
  lastPoint = point;
  touched.value = placeOf(event);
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
  touched.value = placeOf(event);
  send({ kind: "touch", phase: "move", ...point });
}

function pointerEnd(event: PointerEvent) {
  if (activePointer !== event.pointerId) return;
  const point = pointOf(event) ?? lastPoint;
  activePointer = null;
  lastPoint = null;
  touched.value = null;
  if (screen.value?.hasPointerCapture(event.pointerId)) screen.value.releasePointerCapture(event.pointerId);
  if (point) send({ kind: "touch", phase: "end", ...point });
}

function pointerCancel(event: PointerEvent) {
  if (activePointer !== event.pointerId) return;
  const point = lastPoint;
  activePointer = null;
  lastPoint = null;
  touched.value = null;
  if (point) send({ kind: "touch", phase: "end", ...point });
}

/** A key by its number: a keycode of Android, or a USB usage for a simulator. */
function sendKey(down: boolean, key: number, meta = 0) {
  send(isAndroid.value ? { kind: "keycode", down, keycode: key, meta } : { kind: "key", down, usage: key });
}

function releaseHeldKeys() {
  for (const key of heldKeys) sendKey(false, key);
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
  // Stays for the app, which makes a paste event of it. The simulator must not hold Command meanwhile.
  if (event.type === "keydown" && hasMainModifier(event) && event.code === "KeyV") {
    releaseHeldKeys();
    return;
  }
  const key = (isAndroid.value ? keycodeOf : usageOf)(event.code);
  // An emulator takes the character itself, so that the layout of the user's keyboard holds. A key that went down
  // by its number, as with Ctrl, also goes up by it.
  const isHeld = event.type === "keyup" && key !== undefined && heldKeys.has(key);
  if (isAndroid.value && !isHeld && !event.metaKey && !event.ctrlKey && isAndroidChar(event.key)) {
    event.preventDefault();
    event.stopPropagation();
    if (event.type === "keydown") send({ kind: "text", text: event.key });
    return;
  }
  if (key === undefined) return;
  event.preventDefault();
  event.stopPropagation();
  if (event.type === "keydown") {
    heldKeys.add(key);
    sendKey(true, key, metaOf(event));
  } else if (heldKeys.delete(key)) {
    sendKey(false, key, metaOf(event));
  }
}

function press(button: DeviceButton) {
  send({ kind: "button", button });
}

function rotate() {
  send({ kind: "turn", orientation: isLandscape.value ? "portrait" : "landscape_left" });
}

onBeforeUnmount(() => {
  window.clearTimeout(addedTimer);
  endWheel();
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
      <h2 class="name" :title="device.name">{{ device.name }}</h2>
      <span v-if="isInside" class="kind" role="status">Esc to leave</span>
      <span v-else class="kind" :title="kind">{{ kind }}</span>
    </header>
    <div v-if="problem" class="failed">
      <p class="problem" role="alert">{{ problem }}</p>
      <Button @click="retry">Try again</Button>
    </div>
    <template v-else>
      <div class="room">
        <div
          class="phone"
          :class="{ tablet: isTablet, typing: isInside }"
          :style="{ '--width': shape.width, '--height': shape.height }"
        >
          <div
            v-if="hasPicture && geometry"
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
            @wheel="wheel"
            @paste.prevent="paste"
            @contextmenu.prevent
            @keydown="keyEvent"
            @keyup="keyEvent"
          >
            <img
              v-if="picture"
              class="picture"
              :src="picture"
              alt=""
              draggable="false"
              :style="pictureStyle"
              @load="pictureLoaded"
            />
          </div>
          <div v-else class="screen waiting" role="status">
            <span data-progress>Connecting to the {{ noun }}…</span>
          </div>
          <!-- Beside the screen and not in it, because the video takes the place of all that is in it. -->
          <div class="glass" aria-hidden="true">
            <Transition name="touch">
              <span v-if="touched" class="touch" :style="{ left: `${touched.x * 100}%`, top: `${touched.y * 100}%` }" />
            </Transition>
          </div>
        </div>
      </div>
      <p v-if="inputProblem" class="problem" role="alert">{{ inputProblem }}</p>
      <div class="foot">
        <div class="dock" role="toolbar" aria-label="Simulator controls" @mousedown.prevent>
          <IconButton v-if="isAndroid" :icon="CaretLeft" label="Back" :disabled="!isReady" @click="press('back')" />
          <IconButton :icon="Home" label="Home" :disabled="!isReady" @click="press('home')" />
          <IconButton :icon="Grid" label="App switcher" :disabled="!isReady" @click="press('app_switcher')" />
          <IconButton :icon="Lock" label="Lock" :disabled="!isReady" @click="press('lock')" />
          <IconButton
            :icon="PhoneRotate"
            :label="isLandscape ? 'Rotate upright' : 'Rotate to landscape'"
            :disabled="!isReady"
            @click="rotate"
          />
          <span class="line" aria-hidden="true" />
          <button
            type="button"
            class="add"
            title="Add a picture of the screen to the message"
            aria-label="Add a picture of the screen to the message"
            :disabled="!isReady"
            @click="takePicture"
          >
            <component
              :is="isAdded ? Check : Camera"
              :key="String(isAdded)"
              class="mark"
              :size="18"
              aria-hidden="true"
            />
            <span class="words" aria-live="polite">{{ isAdded ? "Added" : "Add to chat" }}</span>
          </button>
        </div>
      </div>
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
  gap: var(--space-2);
  height: var(--header-height);
  padding-inline: var(--space-2) var(--space-3);
  font-size: var(--text-small);
}

.name,
.kind {
  min-width: 0;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
  pointer-events: none;
}

.name {
  flex: 0 1 auto;
  margin: 0;
  font-size: inherit;
  font-weight: 600;
}

/* Gives way before the name does. */
.kind {
  flex: 0 1000 auto;
  color: var(--text-tertiary);
}

.room {
  --bezel: 6px;
  container: room / size;
  display: grid;
  flex: 1;
  place-items: center;
  min-height: 0;
  margin: var(--space-2) var(--space-3);
}

/* Only the edge of the device, so that its screen gets the room. */
.phone {
  --screen-w: min(calc(100cqw - 2 * var(--bezel)), calc((100cqh - 2 * var(--bezel)) * var(--width) / var(--height)));
  --screen-h: calc(var(--screen-w) * var(--height) / var(--width));
  --corner: calc(min(var(--screen-w), var(--screen-h)) * 0.13);
  position: relative;
  padding: var(--bezel);
  border-radius: calc(var(--corner) + var(--bezel));
  background: var(--bg-raised);
  box-shadow:
    0 0 0 1px var(--border-strong),
    var(--shadow-panel);
  transition: box-shadow var(--duration-fast) var(--ease-out);
}

.phone.tablet {
  --corner: calc(min(var(--screen-w), var(--screen-h)) * 0.04);
}

/* The keys go to the device now. */
.phone.typing {
  box-shadow:
    0 0 0 2px var(--accent-text),
    var(--shadow-panel);
}

.screen {
  position: relative;
  width: var(--screen-w);
  aspect-ratio: var(--width) / var(--height);
  border-radius: var(--corner);
  background: var(--bg-root);
  outline: none;
  overflow: hidden;
  touch-action: none;
  user-select: none;
}

.waiting {
  display: grid;
  place-items: center;
  padding: var(--space-4);
  color: var(--text-tertiary);
  font-size: var(--text-small);
  text-align: center;
}

.waiting > span {
  animation: wait 1.6s ease-in-out infinite alternate;
}

@keyframes wait {
  from {
    opacity: 0.45;
  }
}

.glass {
  position: absolute;
  inset: var(--bezel);
  border-radius: var(--corner);
  overflow: hidden;
  pointer-events: none;
}

/* Light and dark, so that it shows on every app. */
.touch {
  position: absolute;
  width: 30px;
  height: 30px;
  margin: -15px;
  border: 1px solid rgba(255, 255, 255, 0.7);
  border-radius: 50%;
  background: rgba(140, 140, 150, 0.35);
  box-shadow: 0 0 0 1px rgba(0, 0, 0, 0.25);
}

.touch-leave-active {
  transition: opacity 0.2s var(--ease-out);
}

.touch-leave-to {
  opacity: 0;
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

/* The video, which is not part of this template. */
.screen :deep(canvas) {
  display: block;
  width: 100%;
  height: 100%;
  pointer-events: none;
}

.foot {
  container: foot / inline-size;
  display: flex;
  flex: none;
  justify-content: center;
  padding: var(--space-1) var(--space-2) var(--space-2);
}

.dock {
  display: flex;
  align-items: center;
  gap: 2px;
  padding: var(--space-1);
  border-radius: 16px;
  background: var(--bg-raised);
  box-shadow: var(--shadow-panel);
}

.line {
  width: 1px;
  height: 16px;
  margin-inline: var(--space-1);
  background: var(--border-default);
}

.add {
  display: flex;
  align-items: center;
  justify-content: center;
  gap: var(--space-2);
  height: var(--control-size);
  padding: 0 var(--space-3) 0 var(--space-2);
  border: 0;
  border-radius: 12px;
  background: none;
  color: var(--text-secondary);
  font-size: var(--text-small);
  white-space: nowrap;
  transition:
    color var(--duration-fast) var(--ease-out),
    background-color var(--duration-fast) var(--ease-out);
}

.add:is(:hover, :focus-visible):not(:disabled) {
  background: var(--bg-hover);
  color: var(--text-primary);
}

.add:disabled {
  opacity: 0.45;
}

/* As wide as its longer words, so that the dock does not move when they change. */
.words {
  min-width: 72px;
  text-align: left;
}

.mark {
  flex: none;
  animation: change 160ms var(--ease-out);
}

@keyframes change {
  from {
    opacity: 0;
    transform: scale(0.8);
  }
}

@container foot (max-width: 310px) {
  .words {
    display: none;
  }

  .add {
    width: var(--control-size);
    padding: 0;
  }
}

.failed {
  display: grid;
  flex: 1;
  align-content: center;
  justify-items: center;
  gap: var(--space-3);
  max-width: 280px;
  margin-inline: auto;
  text-align: center;
}

.problem {
  margin: 0;
  padding: 0 var(--space-4);
  color: var(--text-danger);
  font-size: var(--text-small);
  text-align: center;
}
</style>
