<script setup lang="ts">
import { computed, onBeforeUnmount, shallowRef, useTemplateRef, watch } from "vue";
import { ArrowLeft, ArrowsRotate, Grid, Home, Lock } from "reicon-vue";
import Button from "../../ui/Button.vue";
import IconButton from "../../ui/IconButton.vue";
import {
  deviceApi,
  type Button as DeviceButton,
  type Device,
  type Orientation,
  type Say,
  type ScreenMessage,
  type Told,
} from "./api";
import { MODIFIER_KEY, usageOf } from "./keys";

/** The live picture of one simulator, with the touches and keys that go back to it. */
const { device, isVisible = true } = defineProps<{ device: Device; isVisible?: boolean }>();
const emit = defineEmits<{ close: [] }>();

interface Geometry {
  /** Of the picture as it is shown. */
  width: number;
  height: number;
  /** How the picture turns to stand upright. */
  rotation: number;
  /** What a touch must be turned by before the hub takes it. */
  inputOrientation: Orientation | undefined;
}

const ROTATION: Record<Orientation, number> = {
  portrait: 0,
  landscape_left: 90,
  landscape_right: -90,
  portrait_upside_down: 180,
};

const screen = useTemplateRef<HTMLElement>("screen");
const picture = shallowRef<string | null>(null);
const config = shallowRef<{ width: number; height: number; orientation: Orientation } | null>(null);
const isReady = shallowRef(false);
const isInside = shallowRef(false);
const problem = shallowRef<string | null>(null);
const inputProblem = shallowRef<string | null>(null);
const text = shallowRef("");
const isSendingText = shallowRef(false);

let screenId: number | null = null;
let generation = 0;
let isConnecting = false;
let currentUrl: string | null = null;
let oldUrl: string | null = null;
let hasDrawn = false;
let activePointer: number | null = null;
let lastPoint: { x: number; y: number } | null = null;
const heldKeys = new Set<number>();

/** The hub sends pictures in the frame of the device, which may be turned from the screen. */
const geometry = computed<Geometry | null>(() => {
  const current = config.value;
  if (!current) return null;
  const degrees = ROTATION[current.orientation];
  const sideways = Math.abs(degrees) === 90;
  const rawLandscape = current.width > current.height;
  // Upright frames that come sideways need no turn, and no turn of the touch.
  const needsRotation = degrees === 180 || (sideways && !rawLandscape);
  return {
    width: sideways ? Math.max(current.width, current.height) : Math.min(current.width, current.height),
    height: sideways ? Math.min(current.width, current.height) : Math.max(current.width, current.height),
    rotation: needsRotation ? degrees : 0,
    inputOrientation: needsRotation ? current.orientation : undefined,
  };
});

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
  const current = config.value;
  return current ? Math.abs(ROTATION[current.orientation]) === 90 : false;
});

function releasePictures() {
  if (oldUrl) URL.revokeObjectURL(oldUrl);
  if (currentUrl) URL.revokeObjectURL(currentUrl);
  oldUrl = null;
  currentUrl = null;
  picture.value = null;
  hasDrawn = false;
}

function showPicture(bytes: ArrayBuffer) {
  const next = URL.createObjectURL(new Blob([bytes], { type: "image/jpeg" }));
  if (oldUrl) URL.revokeObjectURL(oldUrl);
  oldUrl = currentUrl;
  currentUrl = next;
  hasDrawn = false;
  picture.value = next;
}

function requestDrawn() {
  if (!hasDrawn || screenId === null) return;
  hasDrawn = false;
  const id = screenId;
  void deviceApi.drawn(id).catch((reason) => {
    if (screenId === id) fail(reason instanceof Error ? reason.message : String(reason));
  });
}

function pictureLoaded() {
  if (oldUrl) {
    URL.revokeObjectURL(oldUrl);
    oldUrl = null;
  }
  hasDrawn = true;
  requestDrawn();
}

function send(say: Say) {
  const id = screenId;
  if (id === null) return;
  void deviceApi.say(id, say).catch((reason) => {
    if (screenId === id) inputProblem.value = reason instanceof Error ? reason.message : String(reason);
  });
}

function closeScreen() {
  generation++;
  isConnecting = false;
  isReady.value = false;
  const id = screenId;
  screenId = null;
  activePointer = null;
  lastPoint = null;
  heldKeys.clear();
  isInside.value = false;
  if (id !== null) {
    void deviceApi.close(id).catch((reason) => console.error("Could not close the simulator screen.", reason));
  }
  releasePictures();
  config.value = null;
}

function fail(message: string) {
  closeScreen();
  problem.value = message;
}

function openScreen() {
  if (screenId !== null || isConnecting) return;
  const run = ++generation;
  isConnecting = true;
  problem.value = null;
  inputProblem.value = null;
  const onMessage = (message: ScreenMessage) => {
    if (run !== generation) return;
    // Rust sends a raw body as an ArrayBuffer and the rest as parsed JSON.
    if (message instanceof ArrayBuffer) {
      showPicture(message);
      return;
    }
    const told: Told = message;
    if (told.kind === "config") {
      config.value = { width: told.width, height: told.height, orientation: told.orientation };
    } else if (told.kind === "failed") {
      fail(told.message);
    }
  };
  deviceApi
    .open(device.id, onMessage)
    .then((id) => {
      if (run !== generation) {
        void deviceApi.close(id).catch((reason) => console.error("Could not close the simulator screen.", reason));
        return;
      }
      screenId = id;
      isConnecting = false;
      isReady.value = true;
      requestDrawn();
    })
    .catch((reason) => {
      if (run !== generation) return;
      isConnecting = false;
      problem.value = reason instanceof Error ? reason.message : String(reason);
    });
}

function retry() {
  closeScreen();
  problem.value = null;
  inputProblem.value = null;
  openScreen();
}

watch(
  [() => device.id, () => isVisible],
  ([, visible]) => {
    closeScreen();
    problem.value = null;
    inputProblem.value = null;
    if (visible) openScreen();
  },
  { immediate: true },
);
onBeforeUnmount(closeScreen);

const clamp01 = (value: number) => Math.min(1, Math.max(0, value));

/** A place in the picture, as the frame of the hub holds it. */
function pointOf(event: PointerEvent) {
  const box = screen.value?.getBoundingClientRect();
  const shown = geometry.value;
  if (!box || !shown || box.width === 0 || box.height === 0) return null;
  const x = clamp01((event.clientX - box.left) / box.width);
  const y = clamp01((event.clientY - box.top) / box.height);
  switch (shown.inputOrientation) {
    case "landscape_left":
      return { x: y, y: 1 - x };
    case "landscape_right":
      return { x: 1 - y, y: x };
    case "portrait_upside_down":
      return { x: 1 - x, y: 1 - y };
    default:
      return { x, y };
  }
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

async function sendText() {
  if (!text.value || isSendingText.value) return;
  const id = screenId;
  if (id === null) return;
  isSendingText.value = true;
  inputProblem.value = null;
  try {
    await deviceApi.copyIn(device.id, text.value);
    if (screenId !== id) return;
    const keyV = usageOf("KeyV")!;
    await deviceApi.say(id, { kind: "key", down: true, usage: MODIFIER_KEY.command });
    await deviceApi.say(id, { kind: "key", down: true, usage: keyV });
    await deviceApi.say(id, { kind: "key", down: false, usage: keyV });
    await deviceApi.say(id, { kind: "key", down: false, usage: MODIFIER_KEY.command });
    if (screenId === id) text.value = "";
  } catch (reason) {
    inputProblem.value = reason instanceof Error ? reason.message : String(reason);
  } finally {
    isSendingText.value = false;
  }
}

function enterText(event: KeyboardEvent) {
  if (event.isComposing) return;
  event.preventDefault();
  void sendText();
}
</script>

<template>
  <section class="device" :aria-label="device.name">
    <header class="bar">
      <IconButton small :icon="ArrowLeft" label="All simulators" @click="emit('close')" />
      <h2 class="name">{{ device.name }}</h2>
    </header>
    <div class="controls" role="toolbar" aria-label="Simulator controls">
      <IconButton small :icon="Home" label="Home" :disabled="!isReady" @click="press('home')" />
      <IconButton small :icon="Lock" label="Lock" :disabled="!isReady" @click="press('lock')" />
      <IconButton small :icon="Grid" label="App switcher" :disabled="!isReady" @click="press('app_switcher')" />
      <IconButton
        small
        :icon="ArrowsRotate"
        :label="isLandscape ? 'Rotate upright' : 'Rotate to landscape'"
        :disabled="!isReady"
        @click="rotate"
      />
    </div>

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
          ref="screen"
          class="screen"
          tabindex="0"
          role="application"
          :aria-label="`${device.name} screen. Escape leaves it.`"
          :style="{ '--width': geometry.width, '--height': geometry.height }"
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
        <p v-else class="waiting" role="status">Connecting to the simulator…</p>
      </div>
      <div class="text">
        <input
          v-model="text"
          class="field"
          type="text"
          placeholder="Text to send"
          aria-label="Text to send to the simulator"
          autocomplete="off"
          spellcheck="false"
          :disabled="!isReady"
          @keydown.enter="enterText"
        />
        <Button :disabled="!isReady || !text || isSendingText" @click="sendText">Send</Button>
      </div>
      <p v-if="inputProblem" class="problem" role="alert">{{ inputProblem }}</p>
      <p class="hint">
        {{
          isInside
            ? "Your keys go to the simulator. Esc takes them back."
            : "Tap the screen to focus it. Type or send text above."
        }}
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
  padding-right: var(--space-2);
}

.name {
  flex: 1;
  min-width: 0;
  margin: 0;
  overflow: hidden;
  font-size: var(--text-small);
  font-weight: 600;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.controls {
  display: flex;
  flex: none;
  align-items: center;
  justify-content: center;
  gap: var(--space-1);
  padding: 0 var(--space-2) var(--space-1);
}

.room {
  container: room / size;
  display: grid;
  flex: 1;
  place-items: center;
  min-height: 0;
  margin-inline: var(--space-3);
}

.screen {
  position: relative;
  width: min(100cqw, 100cqh * var(--width) / var(--height));
  aspect-ratio: var(--width) / var(--height);
  border-radius: var(--radius-medium);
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

.text {
  display: flex;
  flex: none;
  align-items: center;
  gap: var(--space-2);
  margin: var(--space-3) var(--space-3) 0;
  padding-left: var(--space-2);
  border-radius: var(--radius-medium);
  background: var(--bg-panel);
}

.text:focus-within {
  background: var(--bg-hover);
}

.field {
  flex: 1;
  min-width: 0;
  height: var(--control-size);
  padding: 0;
  border: 0;
  outline: none;
  background: none;
  color: var(--text-primary);
  font: inherit;
  font-size: var(--text-small);
}

.field::placeholder {
  color: var(--text-tertiary);
}

.field:disabled {
  opacity: 0.4;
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
