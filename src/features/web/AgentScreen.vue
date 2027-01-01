<script setup lang="ts">
import { shallowRef, useTemplateRef } from "vue";
import { X } from "reicon-vue";
import { hasMainModifier } from "../../lib/platform";
import IconButton from "../../ui/IconButton.vue";
import { nameOf, useBrowserScreen } from "./agent-screen";

/** The browser of an agent, live. The user can work in it too, such as to sign in. */
const { port } = defineProps<{ port: number }>();
const emit = defineEmits<{
  gone: [];
  told: [url: string, title: string];
  showTab: [tab: string];
  closeTab: [tab: string];
  /** The keys are for the app again. */
  leave: [];
}>();

const { picture, size, tabs, drawn, send } = useBrowserScreen(
  () => port,
  24,
  () => emit("gone"),
  (url, title) => emit("told", url, title),
);

const screen = useTemplateRef<HTMLElement>("screen");
const isInside = shallowRef(false);
defineExpose({ focus: () => screen.value?.focus() });

/** As the Chrome DevTools Protocol counts them. */
const modifiersOf = (event: MouseEvent | KeyboardEvent) =>
  (event.altKey ? 1 : 0) | (event.ctrlKey ? 2 : 0) | (event.metaKey ? 4 : 0) | (event.shiftKey ? 8 : 0);

const BUTTONS = ["left", "middle", "right"];

function sendMouse(event: MouseEvent, eventType: string, more: object = {}) {
  const box = screen.value?.getBoundingClientRect();
  if (!box || !size.value) return;
  send({
    type: "input_mouse",
    eventType,
    x: Math.round(((event.clientX - box.left) / box.width) * size.value.deviceWidth),
    y: Math.round(((event.clientY - box.top) / box.height) * size.value.deviceHeight),
    modifiers: modifiersOf(event),
    ...more,
  });
}

const press = (event: PointerEvent) => {
  screen.value?.setPointerCapture(event.pointerId); // A drag can end outside.
  sendMouse(event, "mousePressed", { button: BUTTONS[event.button] ?? "none", clickCount: clicks(event) });
};
const release = (event: PointerEvent) =>
  sendMouse(event, "mouseReleased", { button: BUTTONS[event.button] ?? "none", clickCount: count });
const move = (event: PointerEvent) =>
  sendMouse(event, "mouseMoved", { button: event.buttons & 1 ? "left" : "none", buttons: event.buttons });
const scroll = (event: WheelEvent) => sendMouse(event, "mouseWheel", { deltaX: event.deltaX, deltaY: event.deltaY });

let count = 0;
let last = 0;
/** A pointer event does not tell a double click. */
function clicks({ timeStamp }: PointerEvent): number {
  count = timeStamp - last < 400 ? count + 1 : 1;
  last = timeStamp;
  return count;
}

function sendKey(event: KeyboardEvent) {
  // The way out for the keyboard, because the page gets every other key.
  if (event.key === "Escape") {
    if (event.type === "keydown") emit("leave");
    return;
  }
  // Becomes a paste event, which has the text.
  if (hasMainModifier(event) && event.key.toLowerCase() === "v") return;
  event.preventDefault();
  event.stopPropagation();
  const isText = event.key.length === 1 && !event.metaKey && !event.ctrlKey;
  send({
    type: "input_keyboard",
    eventType: event.type === "keydown" ? "keyDown" : "keyUp",
    key: event.key,
    code: event.code,
    windowsVirtualKeyCode: event.keyCode,
    modifiers: modifiersOf(event),
    ...(event.type === "keydown" && { text: isText ? event.key : event.key === "Enter" ? "\r" : undefined }),
  });
}

function paste(event: ClipboardEvent) {
  const text = event.clipboardData?.getData("text/plain");
  if (text) send({ type: "input_keyboard", eventType: "char", text });
}
</script>

<template>
  <div class="agent-screen">
    <ul v-if="tabs.length > 1" class="tabs" aria-label="Tabs of the agent">
      <li v-for="tab in tabs" :key="tab.tabId" class="tab" :class="{ active: tab.active }">
        <button
          type="button"
          class="name"
          :title="tab.url"
          :aria-current="tab.active ? 'true' : undefined"
          @click="emit('showTab', tab.tabId)"
        >
          {{ nameOf(tab) || "Empty page" }}
        </button>
        <IconButton
          small
          :icon="X"
          :label="`Close ${nameOf(tab) || 'the empty page'}`"
          @click="emit('closeTab', tab.tabId)"
        />
      </li>
    </ul>
    <div class="room">
      <div
        v-if="picture && size"
        ref="screen"
        class="screen"
        tabindex="0"
        role="application"
        aria-label="The page. Escape leaves it."
        :style="{ '--width': size.deviceWidth, '--height': size.deviceHeight }"
        @focus="isInside = true"
        @blur="isInside = false"
        @pointerdown="press"
        @pointerup="release"
        @pointermove="move"
        @wheel.prevent="scroll"
        @contextmenu.prevent
        @keydown="sendKey"
        @keyup="sendKey"
        @paste.prevent="paste"
      >
        <img class="picture" :src="picture" alt="" draggable="false" @load="drawn" @error="drawn" />
      </div>
      <p v-else class="empty">Waiting for the page…</p>
    </div>
    <p class="hint">
      {{ isInside ? "Your keys go to the page. Esc takes them back." : "Live. Click the page to take over." }}
    </p>
  </div>
</template>

<style scoped>
.agent-screen {
  display: flex;
  flex-direction: column;
  width: 100%;
  height: 100%;
  min-width: 0;
}

.tabs {
  display: flex;
  flex: none;
  gap: var(--space-1);
  margin: 0;
  padding: 0 var(--space-3) var(--space-2);
  overflow-x: auto;
  list-style: none;
  scrollbar-width: none;
}

.tab {
  display: flex;
  flex: 0 1 180px;
  align-items: center;
  min-width: 80px;
  border-radius: var(--radius-small);
  color: var(--text-secondary);
}

.tab:is(:hover, .active) {
  background: var(--bg-hover);
  color: var(--text-primary);
}

.name {
  flex: 1;
  min-width: 0;
  height: 28px;
  padding-inline: var(--space-2) 0;
  overflow: hidden;
  border: 0;
  background: none;
  color: inherit;
  font: inherit;
  font-size: var(--text-small);
  text-align: left;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.hint {
  flex: none;
  margin: 0;
  padding: var(--space-2) var(--space-3);
  color: var(--text-tertiary);
  font-size: var(--text-small);
  text-align: center;
}

.room {
  container: room / size;
  display: grid;
  flex: 1;
  place-items: start center;
  min-height: 0;
  margin-inline: var(--space-3);
}

/* As large as it fits, in the shape of the page. */
.screen {
  width: min(100cqw, 100cqh * var(--width) / var(--height));
  aspect-ratio: var(--width) / var(--height);
  border-radius: var(--radius-medium);
  outline-offset: 2px;
  overflow: hidden;
  touch-action: none;
}

.picture {
  display: block;
  width: 100%;
  height: 100%;
}

.empty {
  align-self: center;
  color: var(--text-tertiary);
  font-size: var(--text-small);
}
</style>
