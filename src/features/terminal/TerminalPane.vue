<script setup lang="ts">
import { computed, inject, onBeforeUnmount, onMounted, shallowRef, useTemplateRef, watch } from "vue";
import { isBeside, leavesFocus } from "../../ui/beside";
import { appZoom } from "../../lib/app-zoom";
import { useFileDrop } from "../../lib/file-drop";
import { PAGE_SHOWN } from "../../lib/page-shown";
import { hasMainModifier, isMac, isWindows } from "../../lib/platform";
import { clampFontSize, useSettingsStore } from "../../lib/settings";
import { terminalApi, type GridSize, type KeyInput, type PointerInput, type TerminalInput, type TerminalLink } from "./api";
import { KeyReader, readModifiers } from "./keyboard";
import { decodeFrame, type FrameHeader } from "./render/frame";
import { TerminalRenderer } from "./render/renderer";
import { quotePaths } from "./shell-quote";
import TerminalScrollbar from "./TerminalScrollbar.vue";
import { readColor, readTerminalTheme } from "./theme";

const { terminalId } = defineProps<{ terminalId: number | null }>();

const emit = defineEmits<{
  /** The grid that fits. Comes first, so a shell can start at the right size. */
  measured: [size: GridSize];
  /** Text with line breaks needs a yes from the user before it runs. */
  confirmPaste: [text: string];
  error: [message: string];
}>();

const BLINK_INTERVAL = 530;
/** Lets a sidebar or window finish most of its movement before the text reflows. */
const RESIZE_DELAY = 60;

const settings = useSettingsStore();
/** Out of sight, in a hidden space of the right sidebar, it draws nothing and asks for no frames. */
const pageShown = inject(PAGE_SHOWN, null);
const isHidden = () => pageShown?.value === false;

const host = useTemplateRef<HTMLElement>("host");
const canvas = useTemplateRef<HTMLCanvasElement>("canvas");
const input = useTemplateRef<HTMLTextAreaElement>("input");

const header = shallowRef<FrameHeader | null>(null);
const focused = shallowRef(false);
const link = shallowRef<TerminalLink | null>(null);
const keys = new KeyReader();

let renderer: TerminalRenderer | null = null;
const size = shallowRef<GridSize | null>(null);
let attached: { id: number; channel: number } | null = null;
let drawRequest = 0;
/** The engine waits for this before it sends the next frame. */
let owesReply: number | null = null;
let blinkVisible = true;
let blinkTimer: number | undefined;
let resizeTimer: number | undefined;

const ratio = () => window.devicePixelRatio || 1;
/** What a media query of the resolution compares with. WebKit leaves the zoom of the app out of it. */
const queriedRatio = () => (isWindows ? ratio() : Math.round((ratio() / appZoom) * 100) / 100);
/** The one that the font was measured for. */
let fontRatio = 0;

function report(reason: unknown): void {
  emit("error", reason instanceof Error ? reason.message : String(reason));
}

function send(message: TerminalInput): void {
  if (terminalId !== null) terminalApi.input(terminalId, message).catch(report);
}

// Drawing

function requestDraw(): void {
  drawRequest ||= requestAnimationFrame(() => {
    drawRequest = 0;
    const shape = header.value?.cursor.shape ?? "hidden";
    const outOfFocus = !focused.value && shape !== "hidden";
    renderer?.draw({
      cursorShape: outOfFocus ? "hollow" : blinkVisible || !cursorBlinks.value ? shape : "hidden",
      blinkVisible,
      link: link.value,
    });
    if (owesReply !== null) {
      const id = owesReply;
      owesReply = null;
      // Fails only when the terminal was closed in the meantime.
      terminalApi.drawn(id).catch(() => undefined);
    }
  });
}

const cursorBlinks = computed(
  () => focused.value && settings.terminalCursorBlinks && header.value?.cursor.blinks !== false,
);

function restartBlink(): void {
  window.clearInterval(blinkTimer);
  blinkVisible = true;
  if (isHidden()) return;
  blinkTimer = window.setInterval(() => {
    blinkVisible = !blinkVisible;
    if (document.visibilityState === "visible") requestDraw();
  }, BLINK_INTERVAL);
}

function attach(): void {
  detach();
  const id = terminalId;
  if (id === null || !renderer || !size.value || isHidden()) return;
  send({ type: "resize", size: size.value });
  // The theme can have changed while the page did not know this terminal, such as before a reload.
  terminalApi.setTheme(id, readTerminalTheme()).catch(report);
  const { channel, done } = terminalApi.attach(id, (buffer) => {
    if (attached?.channel !== channel || !renderer) return;
    const frame = decodeFrame(buffer);
    renderer.apply(frame);
    header.value = frame.header;
    owesReply = id;
    requestDraw();
  });
  attached = { id, channel };
  done.catch(report);
}

function detach(): void {
  owesReply = null;
  link.value = null;
  if (!attached) return;
  // Fails only when the terminal is already closed.
  terminalApi.detach(attached.id, attached.channel).catch(() => undefined);
  attached = null;
}

function createRenderer(): void {
  if (!canvas.value) return;
  const color = readColor("--terminal-selection");
  renderer = new TerminalRenderer(
    canvas.value,
    [((color >> 16) & 255) / 255, ((color >> 8) & 255) / 255, (color & 255) / 255, 1],
    // The sidebar has another color than the center, and a picture at its end.
    isBeside(canvas.value),
  );
  applyFont();
}

function applyFont(): void {
  const family = getComputedStyle(document.documentElement).getPropertyValue("--font-mono");
  fontRatio = ratio();
  renderer?.setFont({ family, size: Math.round(settings.terminalFontSize * fontRatio) });
  fit();
  requestDraw();
}

/** Sizes the grid to the space, and puts it on whole device pixels. */
function fit(): void {
  if (!host.value || !canvas.value || !renderer || isHidden()) return;
  const scale = ratio();
  const { cell } = renderer;
  const bounds = host.value.getBoundingClientRect();
  if (bounds.width === 0 || bounds.height === 0) return;
  const next: GridSize = {
    cols: Math.max(2, Math.floor((host.value.clientWidth * scale) / cell.width)),
    rows: Math.max(1, Math.floor((host.value.clientHeight * scale) / cell.height)),
    cellWidth: cell.width,
    cellHeight: cell.height,
  };
  canvas.value.style.left = `${Math.ceil(bounds.left * scale) / scale - bounds.left}px`;
  canvas.value.style.top = `${Math.ceil(bounds.top * scale) / scale - bounds.top}px`;
  canvas.value.style.width = `${(next.cols * cell.width) / scale}px`;
  canvas.value.style.height = `${(next.rows * cell.height) / scale}px`;

  const previous = size.value;
  const keys = Object.keys(next) as (keyof GridSize)[];
  if (previous && keys.every((key) => previous[key] === next[key])) return;
  size.value = next;
  send({ type: "resize", size: next });
  emit("measured", next);
}

function scheduleFit(): void {
  window.clearTimeout(resizeTimer);
  resizeTimer = window.setTimeout(fit, RESIZE_DELAY);
}

// Keyboard

function handleKey(event: KeyboardEvent): void {
  const isShortcut = isMac ? event.metaKey : event.ctrlKey && event.shiftKey;
  if (event.type === "keydown" && isShortcut) {
    if (runShortcut(event)) event.preventDefault();
    return;
  }
  if (event.metaKey) return;
  if (copiesOrPastes(event)) return;
  const key = keys.read(event);
  if (!key) return;
  event.preventDefault();
  if (key.action === "release" && !header.value?.wantsKeyRelease) return;
  restartBlink();
  send({ type: "key", ...key });
}

/** Ctrl+C and Ctrl+V as in other apps of the system, when the user wants that. */
function copiesOrPastes(event: KeyboardEvent): boolean {
  const isPlainCtrl = event.ctrlKey && !event.shiftKey && !event.altKey;
  if (isMac || !isPlainCtrl || !settings.terminalCopiesWithCtrl) return false;
  if (event.code === "KeyV") return true; // The browser then sends the paste event.
  if (event.code !== "KeyC") return false;
  event.preventDefault();
  const key = keys.read(event);
  if (key?.action === "press") void copyOrStop(key);
  return true;
}

/** Ctrl+C stops the program when there is nothing to copy, also right after a copy. */
async function copyOrStop(key: KeyInput): Promise<void> {
  if (terminalId === null) return;
  try {
    if (await terminalApi.copy(terminalId)) send({ type: "deselect" });
    else send({ type: "key", ...key });
  } catch (reason) {
    report(reason);
  }
}

function runShortcut(event: KeyboardEvent): boolean {
  switch (event.code) {
    case "KeyC":
      void copy();
      return true;
    case "KeyA":
      send({ type: "selectAll" });
      return true;
    case "KeyK":
      send({ type: "clear" });
      return true;
    case "Equal":
      settings.terminalFontSize = clampFontSize(settings.terminalFontSize + 1);
      return true;
    case "Minus":
      settings.terminalFontSize = clampFontSize(settings.terminalFontSize - 1);
      return true;
    case "Digit0":
      settings.terminalFontSize = clampFontSize(Number.NaN);
      return true;
    default:
      return false;
  }
}

/** Text from an input method, the emoji picker, dictation or a dead key. */
function handleText(event: Event): void {
  if ((event as InputEvent).isComposing || !input.value) return;
  const text = input.value.value;
  input.value.value = "";
  if (text) send({ type: "text", text });
}

async function copy(): Promise<void> {
  if (terminalId === null) return;
  await terminalApi.copy(terminalId).catch(report);
}

async function paste(text: string, confirmed = false): Promise<void> {
  if (terminalId === null || text === "") return;
  try {
    const result = await terminalApi.paste(terminalId, text, confirmed);
    if (result === "needsConfirmation") emit("confirmPaste", text);
  } catch (reason) {
    report(reason);
  }
}

function handlePaste(event: ClipboardEvent): void {
  event.preventDefault();
  const text = event.clipboardData?.getData("text/plain") ?? "";
  // A picture cannot be typed. Programs that take one, such as coding agents,
  // read it from the clipboard themselves when they get Ctrl+V.
  if (!text && event.clipboardData?.files.length) send({ type: "text", text: "\x16" });
  else void paste(text);
}

// The shell sees the quoted paths as one argument each, so no warning is needed.
const { isOver: filesOver } = useFileDrop(host, (paths) => {
  void paste(`${quotePaths(paths)} `, true);
  focus();
});

// Pointer

let pressed: PointerInput["button"] = "none";
let lastCell = "";
let wheelRest = 0;

function pointerInput(event: MouseEvent, action: PointerInput["action"]): PointerInput {
  const bounds = canvas.value?.getBoundingClientRect();
  return {
    action,
    button: pressed,
    x: (event.clientX - (bounds?.left ?? 0)) * ratio(),
    y: (event.clientY - (bounds?.top ?? 0)) * ratio(),
    modifiers: readModifiers(event),
  };
}

function press(event: PointerEvent): void {
  event.preventDefault(); // Keeps the focus in the hidden text field.
  focus();
  if (hasMainModifier(event) && link.value) {
    terminalApi.openLink(link.value.url).catch(report);
    return;
  }
  const button = (["left", "middle", "right"] as const)[event.button];
  if (!button) return;
  pressed = button;
  host.value?.setPointerCapture(event.pointerId);
  send({ type: "pointer", ...pointerInput(event, "press") });
}

function move(event: PointerEvent): void {
  void findLink(event);
  if (pressed === "none" && !header.value?.mouseMotion) return;
  send({ type: "pointer", ...pointerInput(event, "move") });
}

function release(event: PointerEvent): void {
  if (pressed === "none") return;
  send({ type: "pointer", ...pointerInput(event, "release") });
  const wasSelecting = pressed === "left" && (!header.value?.mouseTracking || event.shiftKey);
  pressed = "none";
  if (wasSelecting && settings.terminalCopiesOnSelect) void copy();
}

function scroll(event: WheelEvent): void {
  // Sideways is for the sidebar, which goes to its next app.
  if (Math.abs(event.deltaX) > Math.abs(event.deltaY)) return;
  event.preventDefault();
  if (!renderer || event.ctrlKey) return;
  const unit = event.deltaMode === WheelEvent.DOM_DELTA_LINE ? 1 : ratio() / renderer.cell.height;
  wheelRest += event.deltaY * unit;
  const lines = Math.trunc(wheelRest);
  if (lines === 0) return;
  wheelRest -= lines;
  send({ type: "wheel", lines, pointer: pointerInput(event, "move") });
}

/** Underlines the address under the pointer while Command is down. */
async function findLink(event: MouseEvent): Promise<void> {
  if (!renderer || terminalId === null || !hasMainModifier(event) || pressed !== "none") {
    setLink(null);
    return;
  }
  const { x, y } = pointerInput(event, "move");
  const column = Math.floor(x / renderer.cell.width);
  const row = Math.floor(y / renderer.cell.height);
  const cell = `${column}:${row}`;
  if (cell === lastCell) return;
  lastCell = cell;
  if (column < 0 || row < 0) return setLink(null);
  const found = await terminalApi.linkAt(terminalId, column, row).catch(() => null);
  if (cell === lastCell) setLink(found);
}

function setLink(next: TerminalLink | null): void {
  if (!next) lastCell = "";
  if (link.value === next) return;
  link.value = next;
  requestDraw();
}

// Life cycle

function focus(): void {
  input.value?.focus({ preventScroll: true });
}

function setFocused(value: boolean): void {
  focused.value = value;
  restartBlink();
  requestDraw();
  send({ type: "focus", focused: value });
}

function handleContextLost(event: Event): void {
  event.preventDefault(); // Asks the browser to restore it.
  renderer = null;
}

function handleContextRestored(): void {
  createRenderer();
  attach();
}

const resizes = new ResizeObserver(scheduleFit);
let ratioQuery: MediaQueryList | null = null;

/** The scale changes when the window moves to another screen. */
function watchRatio(): void {
  ratioQuery?.removeEventListener("change", watchRatio);
  ratioQuery = window.matchMedia(`(resolution: ${queriedRatio()}dppx)`);
  ratioQuery.addEventListener("change", watchRatio);
  if (renderer) applyFont();
}

/** A zoom of the app changes the ratio and the size of the page, but no media query of WebKit. */
function followZoom(): void {
  if (ratio() !== fontRatio && renderer) applyFont();
}

function releaseShortcutKey(event: KeyboardEvent): void {
  if (event.key === "Meta" || event.key === "Control") setLink(null);
}

onMounted(async () => {
  // Cells are measured from the font, so it has to be there first.
  const family = '"JetBrains Mono Variable"';
  const styles = ["400", "700", "italic 400", "italic 700"];
  await Promise.allSettled([
    ...styles.map((style) => document.fonts.load(`${style} 16px ${family}`)),
    document.fonts.load('16px "Symbols Nerd Font Mono"', "\ue0a0"),
  ]);
  if (!host.value) return; // Closed while the font was loading.
  try {
    createRenderer();
  } catch (reason) {
    report(reason);
    return;
  }
  watchRatio();
  // Rare scripts load their part of the font on first use.
  document.fonts.addEventListener("loadingdone", applyFont);
  window.addEventListener("keyup", releaseShortcutKey);
  window.addEventListener("resize", followZoom);
  resizes.observe(host.value);
  attach();
  if (!leavesFocus(host.value)) focus();
});

watch(
  () => terminalId,
  () => {
    header.value = null;
    attach();
    if (!leavesFocus(host.value)) focus();
  },
  // The pane is hidden, and cannot take the focus, until the first terminal is there.
  { flush: "post" },
);
watch(isHidden, (hidden) => {
  if (hidden) {
    detach();
    window.clearInterval(blinkTimer);
  } else {
    fit();
    attach();
    restartBlink();
  }
});
watch(() => settings.terminalFontSize, applyFont);
watch(() => settings.terminalCursorBlinks, requestDraw);

onBeforeUnmount(() => {
  detach();
  resizes.disconnect();
  ratioQuery?.removeEventListener("change", watchRatio);
  document.fonts.removeEventListener("loadingdone", applyFont);
  window.removeEventListener("keyup", releaseShortcutKey);
  window.removeEventListener("resize", followZoom);
  window.clearInterval(blinkTimer);
  window.clearTimeout(resizeTimer);
  cancelAnimationFrame(drawRequest);
  renderer?.dispose();
  renderer = null;
});

defineExpose({ focus, paste });
</script>

<template>
  <div class="pane">
    <div
      ref="host"
      class="grid"
      :class="{ 'over-link': link }"
      @pointerdown="press"
      @pointermove="move"
      @pointerup="release"
      @pointercancel="release"
      @pointerleave="setLink(null)"
      @wheel="scroll"
      @contextmenu.prevent
    >
      <canvas
        ref="canvas"
        class="canvas"
        :class="{ blank: !header }"
        @webglcontextlost="handleContextLost"
        @webglcontextrestored="handleContextRestored"
      />
      <textarea
        ref="input"
        class="input"
        aria-label="Terminal"
        autocapitalize="off"
        autocomplete="off"
        autocorrect="off"
        spellcheck="false"
        :style="{
          left: `${((header?.cursor.x ?? 0) * (size?.cellWidth ?? 0)) / ratio()}px`,
          top: `${((header?.cursor.y ?? 0) * (size?.cellHeight ?? 0)) / ratio()}px`,
        }"
        @keydown="handleKey"
        @keyup="handleKey"
        @input="handleText"
        @compositionend="handleText"
        @paste="handlePaste"
        @copy.prevent="copy"
        @focus="setFocused(true)"
        @blur="setFocused(false)"
      />
    </div>
    <p v-if="filesOver && terminalId !== null" class="drop-hint">Drop to insert the path</p>
    <TerminalScrollbar
      v-if="header"
      v-bind="header.scroll"
      @scroll-to="send({ type: 'scrollTo', row: $event })"
    />
  </div>
</template>

<style scoped>
.pane {
  position: relative;
  height: 100%;
}

.grid {
  position: absolute;
  inset: 0;
  overflow: hidden;
  cursor: text;
}

.over-link {
  cursor: pointer;
}

.canvas {
  position: absolute;
}

/* Black until the first frame brings the colors of the theme. */
.blank {
  visibility: hidden;
}

.drop-hint {
  position: absolute;
  inset: calc(-1 * var(--space-1));
  display: grid;
  place-items: center;
  margin: 0;
  border: 1px solid var(--border-strong);
  border-radius: var(--radius-medium);
  background: var(--bg-scrim);
  font-weight: 600;
  pointer-events: none;
}

/* Takes the keyboard and shows input methods at the cursor. The canvas draws the text. */
.input {
  position: absolute;
  width: 1px;
  height: 1em;
  padding: 0;
  border: 0;
  outline: none;
  opacity: 0;
  resize: none;
  pointer-events: none;
}
</style>
