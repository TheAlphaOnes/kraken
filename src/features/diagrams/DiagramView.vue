<script setup lang="ts">
import { storeToRefs } from "pinia";
import { computed, onBeforeUnmount, shallowRef, useTemplateRef, watch } from "vue";
import { OpenDraw } from "@opendrawjs/nuxt/vue";
import { beforeLeaving } from "../../lib/leaving";
import { isBeside, leavesFocus } from "../../ui/beside";
import OpenProject from "../project/OpenProject.vue";
import { useProjectStore } from "../project/project-store";
import { useThemesStore } from "../themes/themes-store";
import DrawControls from "./DrawControls.vue";
import { hasLooseArrows, tieLooseArrows } from "./agent-drawing";
import { STOCK_BACKGROUND, drawingText, parseDrawing, type DrawingFile } from "./drawing-file";
import { useDrawingsStore } from "./drawings-store";

const SAVE_DELAY = 500;

/** The backgrounds that nobody chose: those of OpenDraw, and of the themes, which older files hold. */
const themes = useThemesStore();
let applied = "";
const isStock = (color: string) =>
  [applied, STOCK_BACKGROUND, "#1c1c2a", "#090f14", "#111322", "#0a0812", "#0c0c0e", "#ffffff", "#fff"].includes(color) ||
  themes.themes.some(({ colors }) => colors["bg-panel"] === color);

type OpenDrawEditor = InstanceType<typeof OpenDraw>["editor"];

/** With an id, it shows only that drawing, in the right sidebar. */
const { only } = defineProps<{ only?: string }>();

const view = useTemplateRef<HTMLElement>("view");
const canvas = useTemplateRef<InstanceType<typeof OpenDraw>>("canvas");
const controls = useTemplateRef<InstanceType<typeof DrawControls>>("controls");
const drawings = useDrawingsStore();
const { error } = storeToRefs(drawings);
const active = computed(() => (only ? drawings.drawingOf(only) : drawings.active));
const { openPath } = storeToRefs(useProjectStore());

/** What the canvas shows. */
const shown = shallowRef<{ key: string; id: string; reloads: number; file: DrawingFile | null } | null>(null);
const problem = shallowRef<string | null>(null);

/** Saves what was just drawn. Null when there is nothing new. */
let saveNow: (() => Promise<void>) | null = null;
let timer: number | undefined;

async function flush() {
  window.clearTimeout(timer);
  const save = saveNow;
  saveNow = null;
  await save?.();
}

// Another drawing is open, or an agent changed this one.
watch(
  () => (active.value ? `${active.value.id} ${active.value.reloads}` : null),
  async (key) => {
    void flush();
    problem.value = null;
    shown.value = null;
    if (!key || !active.value) return;
    const { id, reloads } = active.value;
    try {
      const text = await drawings.read(id);
      let file = text === null ? null : parseDrawing(text);
      // An agent that wrote the file itself does not tie its arrows. The next edit saves the ties.
      if (file && (reloads > 0 || hasLooseArrows(text!))) file = { ...file, elements: tieLooseArrows(file.elements) };
      if (active.value && key === `${active.value.id} ${active.value.reloads}`)
        shown.value = { key, id, reloads, file };
    } catch (reason) {
      problem.value = `Could not open this drawing: ${String(reason)}`;
    }
  },
  { immediate: true },
);

function prepare(editor: OpenDrawEditor) {
  if (!shown.value) return;
  const { id, reloads, file } = shown.value;
  if (file) editor.loadFile(file);
  matchAppBackground(editor);
  const textOf = () => {
    const { viewBackgroundColor: color } = editor.appState;
    return drawingText(editor.elements, isStock(color) ? STOCK_BACKGROUND : color);
  };
  let saved = textOf();
  // The subscription ends with the editor. It also reports zooming and selecting.
  editor.subscribe(() => {
    saveNow = async () => {
      const text = textOf();
      if (text === saved) return;
      saved = text;
      await drawings.save(id, text, reloads);
    };
    window.clearTimeout(timer);
    timer = window.setTimeout(flush, SAVE_DELAY);
  });
  addPinchZoom(editor);
  showAll(editor);
  // OpenDraw hears its shortcuts only while focus is inside it.
  if (!leavesFocus(view.value))
    view.value?.querySelector<HTMLElement>(".opendraw-canvas")?.focus({ preventScroll: true });
}

/** The controls above and below the drawing in the sidebar. */
const TOP = 40;
const BOTTOM = 72;
/** In the center, OpenDraw's toolbar is at the top and the app's bottom bar is at the bottom. */
const CENTER_TOP = 72;
const CENTER_BOTTOM = 78;
/** The space beside it. */
const EDGE = 16;

/** Fits the whole drawing between the controls, so that a new one does not sit in a corner. */
function showAll(editor: OpenDrawEditor) {
  const canvas = view.value?.querySelector<HTMLElement>(".opendraw-canvas");
  if (!canvas) return;
  const beside = isBeside(view.value);
  const top = beside ? TOP : CENTER_TOP;
  const bottom = beside ? BOTTOM : CENTER_BOTTOM;
  const { clientWidth: width, clientHeight: height } = canvas;
  // The editor learns its size only later. Between the controls, nothing lies on the drawing.
  editor.setViewportSize({
    width: Math.max(bottom, width - 2 * EDGE),
    height: Math.max(bottom, height - top - bottom),
  });
  editor.zoomToFitAll();
  editor.setViewportSize({ width, height });
  editor.panBy(EDGE, top);
}

const forget = beforeLeaving(flush);
onBeforeUnmount(() => {
  void flush();
  forget();
});

/** WebKit only. Other engines report a pinch as Ctrl + wheel, which OpenDraw handles. */
interface GestureEvent extends UIEvent {
  scale: number;
  clientX: number;
  clientY: number;
}

// The listeners leave with the canvas they are on.
function addPinchZoom(editor: OpenDrawEditor) {
  const canvas = view.value?.querySelector<HTMLElement>(".opendraw-canvas");
  if (!canvas) return;
  let startZoom = 1;

  canvas.addEventListener("gesturestart", (event) => {
    event.preventDefault();
    startZoom = editor.viewport.zoom;
  });
  canvas.addEventListener("gesturechange", (event) => {
    event.preventDefault();
    const { scale, clientX, clientY } = event as GestureEvent;
    const { left, top } = canvas.getBoundingClientRect();
    editor.zoomAt({ x: clientX - left, y: clientY - top }, startZoom * scale);
  });
}

// A drawing with its own background keeps it. Only a stock one is replaced.
function matchAppBackground(editor: OpenDrawEditor) {
  if (!view.value || !isStock(editor.appState.viewBackgroundColor)) return;
  const background = getComputedStyle(view.value)
    .getPropertyValue(isBeside(view.value) ? "--bg-root" : "--bg-panel")
    .trim();
  // An empty value would paint the canvas white.
  if (!background) return;
  applied = background;
  editor.doc.setAppState({ viewBackgroundColor: background });
}
</script>

<template>
  <div ref="view" class="diagram-view">
    <OpenProject v-if="!openPath" />
    <template v-else>
      <p v-if="problem ?? error" class="problem" role="alert">{{ problem ?? error }}</p>
      <!-- A new key per drawing also gives each one its own undo history. -->
      <OpenDraw
        v-if="shown"
        ref="canvas"
        :key="shown.key"
        theme="dark"
        :ui="only ? 'none' : 'full'"
        :persist="false"
        @ready="prepare"
        @contextmenu="controls?.openMenuAt($event.clientX, $event.clientY)"
      />
      <DrawControls
        v-if="only && canvas"
        ref="controls"
        :key="shown?.key"
        :editor="canvas.editor"
        @show-all="showAll(canvas.editor)"
      />
    </template>
  </div>
</template>

<style scoped>
.diagram-view {
  position: relative;
  container: center / inline-size;
  height: 100%;
}

.problem {
  position: absolute;
  inset: auto 0 calc(var(--bottom-bar-clearance) + var(--space-2));
  z-index: 1;
  width: fit-content;
  margin: 0 auto;
  padding: var(--space-2) var(--space-3);
  border-radius: var(--radius-medium);
  background: var(--bg-raised);
  box-shadow: var(--shadow-panel);
  color: var(--text-danger);
  font-size: var(--text-small);
}

/* Maps OpenDraw's theme variables to the Kraken tokens. */
.diagram-view :deep([data-theme="dark"]) {
  --od-surface: var(--bg-root);
  --od-surface-low: var(--bg-panel);
  --od-ink: var(--text-primary);
  --od-ink-soft: var(--text-secondary);
  --od-keybinding: var(--text-secondary);
  --od-divider: var(--border-default);
  --od-accent: var(--text-secondary);
  --od-accent-soft: var(--bg-selected);
  --od-on-accent-soft: var(--text-primary);
  --od-brand-active: var(--text-primary);
  --od-hover: var(--bg-hover);
  --od-shadow: var(--shadow-panel);
  --od-radius: var(--radius-medium);
}

/* The corner controls share the row of the bottom bar, and move above it when
   the center is too narrow for both. */
.diagram-view :deep(:is(.footer-left, .footer-right)) {
  bottom: var(--space-3);
}

@container center (max-width: 1320px) {
  .diagram-view :deep(:is(.footer-left, .footer-right)) {
    bottom: var(--bottom-bar-clearance);
  }

  .diagram-view :deep(.ui-panel--properties) {
    max-height: calc(100% - var(--od-gutter) * 4 - var(--od-bar) * 2 - var(--bottom-bar-clearance));
  }
}

/* The tools wrap and slide under the menu when they ask the window for its width, not the center. */
@container center (max-width: 700px) {
  .diagram-view :deep(.tool-dock-stack) {
    right: var(--od-gutter);
    left: calc(var(--od-gutter) + var(--od-bar) + var(--space-2));
    width: auto;
    max-width: none;
  }

  .diagram-view :deep(.tool-dock) {
    flex-wrap: nowrap;
    max-width: 100%;
  }

  .diagram-view :deep(.tool-dock .ui-icon-button--lg) {
    flex: 0 1 var(--od-button-lg);
    min-width: 0;
  }

  .diagram-view :deep(.tool-dock .ui-dropdown) {
    min-width: 0;
  }

  .diagram-view :deep(.tool-dock .ui-icon-button__key) {
    display: none;
  }
}

/* "Saved in your browser" is wrong for a desktop app. */
.diagram-view :deep(.welcome__heading) {
  display: none;
}
</style>
