<script setup lang="ts">
import { computed, onBeforeUnmount, shallowRef, useTemplateRef, watch } from "vue";
import {
  BACKGROUND_PALETTE,
  ROUGHNESS_LEVELS,
  STICKY_NOTE_BACKGROUND_PICKS,
  STROKE_PALETTE,
  STROKE_WIDTHS,
  TRANSPARENT,
  colorLabel,
  mostUsedCustomColors,
  themeColor,
  withBoundTexts,
  type ArrowType,
  type ElementStyle,
  type FontFamily,
  type TextAlign,
  type ToolId,
} from "@opendrawjs/core";
import { isActionEnabled, runAction, type EditorController } from "@opendrawjs/editor";
import {
  Copy,
  Cursor,
  Eraser,
  Group,
  Hand,
  Image,
  Lock,
  LockOpen,
  MoreH,
  Pen,
  Redo,
  Stickynote,
  Text,
  Trash,
  Undo,
} from "reicon-vue";
import ChoiceGroup from "../../ui/ChoiceGroup.vue";
import ContextMenu, { type MenuItem } from "../../ui/ContextMenu.vue";
import IconButton from "../../ui/IconButton.vue";
import DrawMark from "./DrawMark.vue";

/**
 * The controls of a drawing in the right sidebar, where those of OpenDraw have no room. One dock has the tools, and
 * what belongs to the chosen one comes out of it.
 */
const { editor } = defineProps<{ editor: EditorController }>();
const emit = defineEmits<{ showAll: [] }>();

/** The editor knows nothing of Vue, and tells about every change. */
const revision = shallowRef(0);
const read = <T,>(get: () => T) => computed(() => (void revision.value, get()));
onBeforeUnmount(editor.subscribe(() => revision.value++));

const activeTool = read(() => editor.activeTool);
const appState = read(() => editor.appState);
const selectedElements = read(() => editor.selectedElements);
const elements = read(() => editor.elements);
const zoom = read(() => editor.viewport.zoom);
const canUndo = read(() => editor.canUndo);
const canRedo = read(() => editor.canRedo);
const toolLocked = read(() => editor.toolLocked);
const hasGrid = read(() => editor.gridSize !== null);

const SHAPES = [
  { tool: "rectangle", label: "Rectangle" },
  { tool: "ellipse", label: "Ellipse" },
  { tool: "diamond", label: "Diamond" },
  { tool: "stickynote", label: "Note" },
] as const;
const ARROWS = [
  { value: "sharp", label: "Straight" },
  { value: "round", label: "Curved" },
  { value: "elbow", label: "Elbow" },
] as const;

type Shape = (typeof SHAPES)[number]["tool"];
const isShape = (tool: string): tool is Shape => SHAPES.some((shape) => shape.tool === tool);

/** The tools of the two groups that were used last. */
const shape = shallowRef<Shape>("rectangle");
const line = shallowRef<"arrow" | "line">("arrow");
watch(
  activeTool,
  (tool) => {
    if (isShape(tool)) shape.value = tool;
    else if (tool === "arrow" || tool === "line") line.value = tool;
  },
  { immediate: true },
);

const lineMark = computed(() => (line.value === "line" ? "line" : appState.value.arrowType));
const tools = computed<{ id: string; tool: ToolId; label: string; isOn: boolean }[]>(() => {
  const tool = activeTool.value;
  return [
    { id: "select", tool: "selection", label: "Select (V)", isOn: tool === "selection" },
    { id: "hand", tool: "hand", label: "Move the canvas (H)", isOn: tool === "hand" },
    { id: "shape", tool: shape.value, label: "Shapes", isOn: isShape(tool) },
    { id: "line", tool: line.value, label: "Arrows and lines", isOn: tool === "arrow" || tool === "line" },
    { id: "pen", tool: "freedraw", label: "Pen (P)", isOn: tool === "freedraw" },
    { id: "text", tool: "text", label: "Text (T)", isOn: tool === "text" },
    { id: "eraser", tool: "eraser", label: "Eraser (E)", isOn: tool === "eraser" },
  ];
});
const toolIndex = computed(() => tools.value.findIndex(({ isOn }) => isOn));

/** What stands above the tools. */
const strip = computed(() => {
  if (selectedElements.value.length > 0) return "selection";
  if (isShape(activeTool.value)) return "shapes";
  return activeTool.value === "arrow" || activeTool.value === "line" ? "lines" : null;
});
function chooseArrow(type: ArrowType) {
  editor.changeArrowType(type);
  editor.setActiveTool("arrow");
}

const run = (action: Parameters<typeof runAction>[1]) => runAction(editor, action);
const isLocked = computed(() => selectedElements.value.some(({ locked }) => locked));
const groupAction = read(() => {
  if (isActionEnabled(editor, "ungroup")) return { id: "ungroup", label: "Ungroup" } as const;
  return isActionEnabled(editor, "group") ? ({ id: "group", label: "Group" } as const) : null;
});

// --- The style ---

const isStyling = shallowRef(false);
const dock = useTemplateRef<HTMLElement>("dock");

/** Whoever goes on drawing wants to see the drawing. */
function closeOutside(event: Event) {
  if (!dock.value?.contains(event.target as Node)) isStyling.value = false;
}
watch(isStyling, (isOpen) => {
  if (isOpen) window.addEventListener("pointerdown", closeOutside, { capture: true });
  else window.removeEventListener("pointerdown", closeOutside, { capture: true });
});
onBeforeUnmount(() => window.removeEventListener("pointerdown", closeOutside, { capture: true }));

const labels = computed(() =>
  withBoundTexts(
    elements.value,
    selectedElements.value.map(({ id }) => id),
  ).flatMap((one) => (one.type === "text" && one.containerId !== null ? [one] : [])),
);
/** What the style is for: the selection, the tool, or else the next shape. */
const kinds = computed<string[]>(() => {
  if (selectedElements.value.length > 0)
    return [...selectedElements.value.map(({ type }) => type), ...(labels.value.length > 0 ? ["text"] : [])];
  return ["selection", "hand", "eraser", "laser", "image"].includes(activeTool.value)
    ? [shape.value]
    : [activeTool.value];
});
const isFor = (...types: string[]) => kinds.value.some((kind) => types.includes(kind));
const isNote = computed(
  () => isFor("stickynote") && kinds.value.every((kind) => kind === "stickynote" || kind === "text"),
);

const style = computed<ElementStyle>(() => {
  const first = selectedElements.value[0];
  if (first) return first;
  const { style, stickyNoteStyle } = appState.value;
  return isNote.value ? { ...style, ...stickyNoteStyle } : style;
});
const textStyle = computed(() => {
  const text = selectedElements.value.flatMap((one) => (one.type === "text" ? [one] : []))[0] ?? labels.value[0];
  if (!text) return appState.value.textStyle;
  return { fontFamily: text.fontFamily, fontSize: text.baseFontSize ?? text.fontSize, textAlign: text.textAlign };
});
const corners = computed(() => {
  const first = selectedElements.value[0];
  const value = first && "roundness" in first ? first.roundness : appState.value.shapeRoundness;
  return value === "round" ? "round" : "sharp";
});
const arrow = computed(() => selectedElements.value.flatMap((one) => (one.type === "arrow" ? [one] : []))[0]);
const arrowType = computed<ArrowType>(() => {
  if (!arrow.value) return appState.value.arrowType;
  return arrow.value.elbowed ? "elbow" : arrow.value.roundness === "round" ? "round" : "sharp";
});
const heads = computed(() =>
  arrow.value ? { start: arrow.value.startArrowhead, end: arrow.value.endArrowhead } : appState.value.arrowheads,
);
const ends = computed(() => {
  const { start, end } = heads.value;
  return start ? (end ? "both" : "start") : end ? "end" : "none";
});
/** Keeps a head that has another form. */
function changeEnds(value: string) {
  editor.changeArrowhead("start", value === "both" || value === "start" ? (heads.value.start ?? "arrow") : null);
  editor.changeArrowhead("end", value === "both" || value === "end" ? (heads.value.end ?? "arrow") : null);
}

const shownColor = (color: string) => themeColor(color, true);
const swatches = computed(() => {
  const strokes = { key: "strokeColor", label: isNote.value ? "Text" : "Color", palette: STROKE_PALETTE } as const;
  const fills = {
    key: "backgroundColor",
    label: "Fill",
    palette: isNote.value ? STICKY_NOTE_BACKGROUND_PICKS : BACKGROUND_PALETTE,
  } as const;
  const hasFill = isFor("rectangle", "ellipse", "diamond", "stickynote", "line", "freedraw");
  return (hasFill ? [strokes, fills] : [strokes]).map(({ key, label, palette }) => {
    const current = style.value[key];
    // Those that were chosen in the center.
    const others = [current, ...mostUsedCustomColors(elements.value, key)].filter((color) => !palette.includes(color));
    return { key, label, current, colors: [...palette, ...new Set(others)].slice(0, 7) };
  });
});

const WIDTHS = [
  { value: "thin", label: "Thin" },
  { value: "medium", label: "Medium" },
  { value: "bold", label: "Bold" },
] as const;
const width = computed(() => WIDTHS.find(({ value }) => STROKE_WIDTHS[value] === style.value.strokeWidth)?.value);
const DASHES = [
  { value: "solid", label: "Solid" },
  { value: "dashed", label: "Dashed" },
  { value: "dotted", label: "Dotted" },
] as const;
const PATTERNS = [
  { value: "hachure", label: "Lines" },
  { value: "cross-hatch", label: "Cross" },
  { value: "solid", label: "Solid" },
] as const;
const LOOKS = [
  { value: "architect", label: "Clean" },
  { value: "artist", label: "Drawn" },
  { value: "cartoonist", label: "Wild" },
] as const;
const look = computed(() => LOOKS.find(({ value }) => ROUGHNESS_LEVELS[value] === style.value.roughness)?.value);
const CORNERS = [
  { value: "sharp", label: "Sharp" },
  { value: "round", label: "Round" },
] as const;
const ENDS = [
  { value: "none", label: "None" },
  { value: "end", label: "End" },
  { value: "both", label: "Both" },
] as const;
const FONTS = [
  { value: "hand", label: "Hand" },
  { value: "normal", label: "Plain" },
  { value: "code", label: "Code" },
] as const;
const SIZES = [
  { value: "16", label: "S" },
  { value: "20", label: "M" },
  { value: "28", label: "L" },
  { value: "36", label: "XL" },
] as const;
const ALIGNS = [
  { value: "left", label: "Left" },
  { value: "center", label: "Center" },
  { value: "right", label: "Right" },
] as const;

// --- The menu ---

const menu = shallowRef<{ x: number; y: number } | null>(null);
const menuItems = computed<MenuItem[]>(() => {
  const nothing = elements.value.length === 0 ? "Nothing is drawn yet" : undefined;
  const ofSelection: MenuItem[] = [
    { label: "Bring to front", run: () => run("bringToFront") },
    { label: "Send to back", run: () => run("sendToBack") },
  ];
  return [
    ...(selectedElements.value.length > 0 ? ofSelection : []),
    { label: "Add a picture", icon: Image, run: () => editor.openImagePicker() },
    {
      label: toolLocked.value ? "Put the tool down after use" : "Keep the tool after use",
      shortcut: "Q",
      run: () => editor.toggleToolLock(),
    },
    { label: hasGrid.value ? "Hide the grid" : "Show the grid", run: () => run("toggleGrid") },
    { label: "Export as PNG", reason: nothing, run: () => run("exportPNG") },
    { label: "Export as SVG", reason: nothing, run: () => run("exportSVG") },
    { label: "Clear the canvas", icon: Trash, isDanger: true, reason: nothing, run: () => run("clearCanvas") },
  ];
});
function openMenu(event: MouseEvent) {
  const { left, bottom } = (event.currentTarget as HTMLElement).getBoundingClientRect();
  menu.value = { x: left, y: bottom + 4 };
}
defineExpose({ openMenuAt: (x: number, y: number) => (menu.value = { x, y }) });

/** The canvas keeps the focus, and with it its shortcuts. A slider needs the press itself. */
function keepFocus(event: MouseEvent) {
  if (!(event.target as HTMLElement).closest("input[type=range]")) event.preventDefault();
}
</script>

<template>
  <div class="top" @mousedown="keepFocus">
    <IconButton small :icon="Undo" label="Undo" shortcut="⌘Z" :disabled="!canUndo" @click="editor.undo()" />
    <IconButton small :icon="Redo" label="Redo" shortcut="⇧⌘Z" :disabled="!canRedo" @click="editor.redo()" />
    <button type="button" class="zoom" title="Show the whole drawing" @click="emit('showAll')">
      {{ Math.round(zoom * 100) }}%
    </button>
    <IconButton small :icon="MoreH" label="More" aria-haspopup="menu" @click="openMenu" />
  </div>
  <ContextMenu v-if="menu" v-bind="menu" :items="menuItems" label="Drawing" @close="menu = null" />

  <div ref="dock" class="dock" @mousedown="keepFocus" @keydown.esc.stop="isStyling = false">
    <Transition name="grow">
      <div v-if="isStyling" class="grow">
        <div class="style" role="group" aria-label="Style">
          <div v-for="{ key, label, current, colors } in swatches" :key="key" class="row">
            <span class="name">{{ label }}</span>
            <div class="swatches" role="group" :aria-label="label">
              <button
                v-for="color in colors"
                :key="color"
                type="button"
                class="swatch"
                :class="{ none: color === TRANSPARENT }"
                :style="{ '--color': shownColor(color) }"
                :aria-label="color === TRANSPARENT ? 'None' : colorLabel(color)"
                :title="color === TRANSPARENT ? 'None' : colorLabel(color)"
                :aria-pressed="color === current"
                @click="editor.changeStyle({ [key]: color })"
              />
            </div>
          </div>
          <div
            v-if="isFor('rectangle', 'ellipse', 'diamond', 'line', 'freedraw') && style.backgroundColor !== TRANSPARENT"
            class="row"
          >
            <span class="name">Pattern</span>
            <ChoiceGroup
              label="Pattern"
              :options="PATTERNS"
              :model-value="style.fillStyle"
              @update:model-value="editor.changeStyle({ fillStyle: $event })"
            />
          </div>
          <div v-if="isFor('rectangle', 'ellipse', 'diamond', 'arrow', 'line', 'freedraw')" class="row">
            <span class="name">Line</span>
            <ChoiceGroup
              label="Width of the line"
              :options="WIDTHS"
              :model-value="width ?? 'medium'"
              @update:model-value="editor.changeStyle({ strokeWidth: STROKE_WIDTHS[$event] })"
            >
              <template #option="{ value }"><DrawMark :name="value" /></template>
            </ChoiceGroup>
            <ChoiceGroup
              label="Kind of line"
              :options="DASHES"
              :model-value="style.strokeStyle"
              @update:model-value="editor.changeStyle({ strokeStyle: $event })"
            >
              <template #option="{ value }"><DrawMark :name="value" /></template>
            </ChoiceGroup>
          </div>
          <div v-if="isFor('arrow')" class="row">
            <span class="name">Arrow</span>
            <ChoiceGroup
              label="Form of the arrow"
              :options="ARROWS"
              :model-value="arrowType"
              @update:model-value="editor.changeArrowType($event)"
            />
          </div>
          <div v-if="isFor('arrow')" class="row">
            <span class="name">Heads</span>
            <ChoiceGroup label="Heads" :options="ENDS" :model-value="ends as 'end'" @update:model-value="changeEnds" />
          </div>
          <div v-if="isFor('rectangle', 'ellipse', 'diamond', 'arrow', 'line', 'stickynote')" class="row">
            <span class="name">Look</span>
            <ChoiceGroup
              label="Look"
              :options="LOOKS"
              :model-value="look ?? 'artist'"
              @update:model-value="editor.changeStyle({ roughness: ROUGHNESS_LEVELS[$event] })"
            />
          </div>
          <div v-if="isFor('rectangle', 'diamond', 'line', 'stickynote')" class="row">
            <span class="name">Corners</span>
            <ChoiceGroup
              label="Corners"
              :options="CORNERS"
              :model-value="corners"
              @update:model-value="editor.changeRoundness($event === 'round' ? 'round' : null)"
            />
          </div>
          <template v-if="isFor('text', 'stickynote')">
            <div class="row">
              <span class="name">Font</span>
              <ChoiceGroup
                label="Font"
                :options="FONTS"
                :model-value="textStyle.fontFamily as FontFamily"
                @update:model-value="editor.changeTextStyle({ fontFamily: $event })"
              />
            </div>
            <div class="row">
              <span class="name">Size</span>
              <ChoiceGroup
                label="Size of the text"
                :options="SIZES"
                :model-value="String(textStyle.fontSize) as '20'"
                @update:model-value="editor.changeTextStyle({ fontSize: Number($event) })"
              />
            </div>
            <div class="row">
              <span class="name">Align</span>
              <ChoiceGroup
                label="Align the text"
                :options="ALIGNS"
                :model-value="textStyle.textAlign as TextAlign"
                @update:model-value="editor.changeTextStyle({ textAlign: $event })"
              />
            </div>
          </template>
          <label class="row">
            <span class="name">Opacity</span>
            <input
              class="slider"
              type="range"
              min="0"
              max="100"
              step="10"
              :value="style.opacity"
              :style="{ '--part': `${style.opacity}%` }"
              @input="editor.changeStyle({ opacity: Number(($event.target as HTMLInputElement).value) })"
            />
          </label>
        </div>
      </div>
    </Transition>

    <Transition name="grow">
      <div v-if="strip" class="grow">
        <div class="strip" role="group" aria-label="For the chosen tool">
          <template v-if="strip === 'selection'">
            <IconButton :icon="Copy" label="Duplicate" shortcut="⌘D" @click="run('duplicate')" />
            <IconButton v-if="groupAction" :icon="Group" :label="groupAction.label" @click="run(groupAction.id)" />
            <IconButton
              :icon="isLocked ? LockOpen : Lock"
              :label="isLocked ? 'Unlock' : 'Lock'"
              @click="run('toggleLock')"
            />
            <IconButton :icon="Trash" label="Delete" shortcut="⌫" @click="run('deleteSelection')" />
          </template>
          <template v-else-if="strip === 'shapes'">
            <button
              v-for="{ tool, label } in SHAPES"
              :key="tool"
              type="button"
              class="tool"
              :aria-label="label"
              :title="label"
              :aria-pressed="activeTool === tool"
              @click="editor.setActiveTool(tool)"
            >
              <Stickynote v-if="tool === 'stickynote'" :size="18" aria-hidden="true" />
              <DrawMark v-else :name="tool" />
            </button>
          </template>
          <template v-else>
            <button
              v-for="{ value, label } in ARROWS"
              :key="value"
              type="button"
              class="tool"
              :aria-label="`${label} arrow`"
              :title="`${label} arrow`"
              :aria-pressed="activeTool === 'arrow' && appState.arrowType === value"
              @click="chooseArrow(value)"
            >
              <DrawMark :name="value" />
            </button>
            <button
              type="button"
              class="tool"
              aria-label="Line"
              title="Line"
              :aria-pressed="activeTool === 'line'"
              @click="editor.setActiveTool('line')"
            >
              <DrawMark name="line" />
            </button>
          </template>
        </div>
      </div>
    </Transition>

    <div class="bar">
      <div class="tools" role="toolbar" aria-label="Drawing tools">
        <span class="marker" :class="{ away: toolIndex < 0 }" :style="{ '--index': Math.max(0, toolIndex) }" />
        <button
          v-for="{ id, tool, label, isOn } in tools"
          :key="id"
          type="button"
          class="tool"
          :aria-label="label"
          :title="label"
          :aria-pressed="isOn"
          @click="editor.setActiveTool(tool)"
        >
          <Cursor v-if="id === 'select'" :size="18" aria-hidden="true" />
          <Hand v-else-if="id === 'hand'" :size="18" aria-hidden="true" />
          <template v-else-if="id === 'shape'">
            <Stickynote v-if="shape === 'stickynote'" :size="18" aria-hidden="true" />
            <DrawMark v-else :name="shape" />
          </template>
          <DrawMark v-else-if="id === 'line'" :name="lineMark" />
          <Pen v-else-if="id === 'pen'" :size="18" aria-hidden="true" />
          <Text v-else-if="id === 'text'" :size="18" aria-hidden="true" />
          <Eraser v-else :size="18" aria-hidden="true" />
        </button>
      </div>
      <button
        type="button"
        class="tool style-button"
        aria-label="Style"
        title="Style"
        :aria-expanded="isStyling"
        @click="isStyling = !isStyling"
      >
        <span
          class="dot"
          :style="{ borderColor: shownColor(style.strokeColor), background: shownColor(style.backgroundColor) }"
        />
      </button>
    </div>
  </div>
</template>

<style scoped>
/* Without a surface. It has the color of the canvas, so that a drawing below it does not disturb. */
.top {
  position: absolute;
  top: 0;
  right: var(--space-2);
  z-index: 2;
  display: flex;
  align-items: center;
  gap: var(--space-1);
  border-radius: var(--radius-medium);
  background: var(--bg-root);
}

.zoom {
  min-width: 44px;
  height: 24px;
  padding: 0 var(--space-1);
  border: 0;
  border-radius: var(--radius-medium);
  background: none;
  color: var(--text-secondary);
  font-size: 12px;
  font-variant-numeric: tabular-nums;
  transition: background-color var(--duration-fast) var(--ease-out);
}

.zoom:is(:hover, :focus-visible) {
  background: var(--bg-hover);
  color: var(--text-primary);
}

.dock {
  position: absolute;
  inset: auto var(--space-2) var(--space-2);
  z-index: 2;
  max-width: 400px;
  margin-inline: auto;
  padding: var(--space-1);
  border-radius: 16px;
  background: var(--bg-panel);
  box-shadow: var(--shadow-panel);
  font-size: var(--text-small);
}

/* The dock grows, and stays one surface. */
.grow {
  display: grid;
  grid-template-rows: 1fr;
}

.grow > * {
  min-height: 0;
}

.grow-enter-active,
.grow-leave-active {
  overflow: hidden;
  transition:
    grid-template-rows 220ms var(--ease-out),
    opacity 220ms var(--ease-out);
}

.grow-enter-from,
.grow-leave-to {
  grid-template-rows: 0fr;
  opacity: 0;
}

.style {
  display: flex;
  flex-direction: column;
  gap: var(--space-2);
  max-height: 60vh;
  padding: var(--space-2) var(--space-2) 0;
  overflow-y: auto;
  scrollbar-width: none;
}

.style::after {
  flex: none;
  height: var(--space-1);
  content: "";
}

.row {
  display: flex;
  flex: none;
  align-items: center;
  gap: var(--space-2);
  min-height: 28px;
}

.name {
  flex: none;
  width: 52px;
  color: var(--text-secondary);
}

.row :deep(.group) {
  flex: 1;
}

.row :deep(.option) {
  flex: 1;
  justify-content: center;
  padding-inline: var(--space-1);
}

.swatches {
  display: flex;
  flex: 1;
  justify-content: space-between;
  max-width: 220px;
}

.swatch {
  width: 24px;
  height: 24px;
  padding: 0;
  border: 3px solid var(--bg-panel);
  border-radius: 50%;
  outline: 0 solid transparent;
  background: var(--color);
  transition: transform var(--duration-fast) var(--ease-out);
}

.swatch.none {
  background: linear-gradient(to top right, transparent 46%, var(--text-tertiary) 46% 54%, transparent 54%)
    var(--bg-hover);
}

.swatch:hover {
  transform: scale(1.1);
}

.swatch[aria-pressed="true"] {
  outline: 2px solid var(--text-primary);
  outline-offset: -1px;
}

.swatch:focus-visible {
  outline: 2px solid var(--focus-ring);
}

.slider {
  flex: 1;
  min-width: 0;
  height: 20px;
  margin: 0;
  appearance: none;
  background: linear-gradient(to right, var(--text-secondary) var(--part), var(--bg-selected) var(--part)) center / 100%
    4px no-repeat;
}

.slider::-webkit-slider-thumb {
  width: 14px;
  height: 14px;
  border-radius: 50%;
  appearance: none;
  background: var(--text-primary);
}

.slider:focus-visible {
  outline: 2px solid var(--focus-ring);
  border-radius: var(--radius-small);
}

.strip {
  display: flex;
  justify-content: center;
  gap: var(--space-1);
  overflow: hidden;
}

.strip > * {
  margin-bottom: var(--space-1);
}

.strip .tool {
  width: 44px;
}

.strip .tool[aria-pressed="true"] {
  background: var(--bg-selected);
}

.bar {
  display: flex;
  align-items: center;
}

.tools {
  position: relative;
  display: grid;
  flex: 1;
  grid-template-columns: repeat(7, minmax(0, 1fr));
}

/* Slides to the chosen tool. */
.marker {
  position: absolute;
  inset: 0 auto 0 0;
  width: calc(100% / 7);
  border-radius: 12px;
  background: var(--bg-selected);
  transform: translateX(calc(var(--index) * 100%));
  transition:
    transform var(--duration-fast) var(--ease-out),
    opacity var(--duration-fast) var(--ease-out);
}

.marker.away {
  opacity: 0;
}

.tool {
  position: relative;
  display: grid;
  place-items: center;
  height: 36px;
  padding: 0;
  border: 0;
  border-radius: 12px;
  background: none;
  color: var(--text-secondary);
  transition:
    color var(--duration-fast) var(--ease-out),
    background-color var(--duration-fast) var(--ease-out);
}

.tool:is(:hover, [aria-pressed="true"], [aria-expanded="true"]) {
  color: var(--text-primary);
}

.tool:focus-visible {
  outline: 2px solid var(--focus-ring);
  outline-offset: -2px;
}

.style-button {
  flex: none;
  width: 44px;
}

.style-button:is(:hover, [aria-expanded="true"]) {
  background: var(--bg-hover);
}

.dot {
  width: 18px;
  height: 18px;
  border: 3px solid;
  border-radius: 50%;
}
</style>
