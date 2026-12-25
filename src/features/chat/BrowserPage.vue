<script setup lang="ts">
import { onMounted, shallowRef, useTemplateRef } from "vue";
import { ArrowLeft } from "reicon-vue";
import { hasMainModifier } from "../../lib/platform";
import IconButton from "../../ui/IconButton.vue";
import { useBrowserScreen } from "./browser-screen";

/** The browser of a chat, in its place. The user can work in it too, such as to sign in. */
const { port, chatTitle } = defineProps<{ port: number; chatTitle: string }>();
const emit = defineEmits<{ close: []; gone: [] }>();

const { picture, size, address, drawn, send } = useBrowserScreen(
  () => port,
  24,
  () => emit("gone"),
);

const page = useTemplateRef<HTMLElement>("page");
const screen = useTemplateRef<HTMLElement>("screen");
const isInside = shallowRef(false);
const toHeader = () => page.value?.querySelector<HTMLElement>("button")?.focus();
onMounted(toHeader);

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
    if (event.type === "keydown") toHeader();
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
  <section ref="page" class="page" aria-label="Browser">
    <header class="header" data-tauri-drag-region @keydown.esc.prevent="emit('close')">
      <IconButton small :icon="ArrowLeft" :label="`Back to ${chatTitle || 'the chat'}`" @click="emit('close')" />
      <span class="chat">{{ chatTitle || "New chat" }}</span>
      <span class="separator" aria-hidden="true">/</span>
      <h1 class="title" :title="address">{{ address || "Empty page" }}</h1>
      <span class="hint">{{ isInside ? "Your keys go to the page. Esc takes them back." : "" }}</span>
    </header>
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
        <img class="picture" :src="picture" alt="" draggable="false" @load="drawn" />
      </div>
      <p v-else class="empty">Waiting for the page…</p>
    </div>
  </section>
</template>

<style scoped>
.page {
  display: flex;
  flex-direction: column;
  height: 100%;
  padding-bottom: var(--view-footer, 0);
}

.header {
  display: flex;
  flex: none;
  align-items: center;
  gap: var(--space-2);
  height: var(--header-height);
  padding-inline: var(--space-2) var(--space-4);
  font-size: var(--text-small);
  white-space: nowrap;
}

.chat {
  flex: 0 100 auto;
  min-width: 48px;
  overflow: hidden;
  color: var(--text-secondary);
  text-overflow: ellipsis;
}

.separator {
  color: var(--text-tertiary);
}

.title {
  min-width: 0;
  margin: 0;
  overflow: hidden;
  font-size: inherit;
  font-weight: 500;
  text-overflow: ellipsis;
}

.hint {
  flex: none;
  margin-left: auto;
  color: var(--text-tertiary);
}

.room {
  container: room / size;
  display: grid;
  flex: 1;
  place-items: center;
  min-height: 0;
  margin: 0 var(--space-3) var(--space-3);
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
  color: var(--text-tertiary);
  font-size: var(--text-small);
}
</style>
