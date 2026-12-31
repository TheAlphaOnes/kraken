<script setup lang="ts">
import { onBeforeUnmount, onMounted, useTemplateRef } from "vue";
import { hasMainModifier, isMac, shortcutLabel } from "../../lib/platform";
import { stepScale, useSettingsStore } from "../../lib/settings";
import { VIEWS, type ViewId } from "../views";
import BottomBar from "./BottomBar.vue";
import SidebarFooter from "./SidebarFooter.vue";
import SidePanel from "./SidePanel.vue";
import { useSidePanel } from "./side-panel";
import { usePanelMotion } from "./use-panel-motion";
import { useWindowControls } from "./window-controls";

const { chat, sizesPerChat } = defineProps<{
  /** The open one. */
  chat?: string;
  /** Each chat has a right sidebar of its own width. */
  sizesPerChat: boolean;
}>();
const emit = defineEmits<{ openChat: [id: string] }>();
const activeView = defineModel<ViewId>("activeView", { required: true });

const left = useSidePanel("left");
const right = useSidePanel("right", () => (sizesPerChat ? chat : undefined));
const { open: leftOpen, floating: leftFloating, docked: leftDocked, width: leftWidth } = left;
const { open: rightOpen, floating: rightFloating, docked: rightDocked, width: rightWidth } = right;

const leftPanel = useTemplateRef("leftPanel");
const rightPanel = useTemplateRef("rightPanel");
const { drag, drop } = usePanelMotion(useTemplateRef<HTMLElement>("center"), useTemplateRef<HTMLElement>("frame"), {
  left: { ...left, element: () => leftPanel.value?.element },
  right: { ...right, element: () => rightPanel.value?.element },
});

// The window buttons belong to the left sidebar, so they leave with it.
useWindowControls(leftOpen);

const shortcuts = { left: shortcutLabel("B"), right: shortcutLabel("B", { alt: true }) };
const settings = useSettingsStore();
/** By the character and not the key, because layouts have plus and minus in other places. */
const ZOOM_STEPS: Record<string, number> = { "+": 1, "=": 1, "-": -1, "0": 0 };
const viewShortcuts = new Map(VIEWS.map((view, index) => [`Digit${index + 1}`, view.id]));

function handleShortcut(event: KeyboardEvent) {
  if (event.defaultPrevented) return;
  // `code`, because Option changes `key` on macOS.
  if (hasMainModifier(event) && event.code === "Comma") {
    event.preventDefault();
    activeView.value = "settings";
    return;
  }
  // Here and not before the views: a terminal or a drawing with the focus has taken its keys by now.
  // Shift is free, because plus needs it on many keyboards.
  if (hasMainModifier(event) && !event.altKey && event.key in ZOOM_STEPS) {
    event.preventDefault();
    settings.appScale = stepScale(settings.appScale, ZOOM_STEPS[event.key]);
    return;
  }
  if (!hasMainModifier(event) || event.shiftKey || event.repeat) return;
  if (!event.altKey) {
    const view = viewShortcuts.get(event.code);
    if (view) {
      event.preventDefault();
      activeView.value = view;
      return;
    }
  }
  if (event.code !== "KeyB") return;
  event.preventDefault();
  if (!event.altKey) left.toggle();
  else right.toggle();
}

onMounted(() => window.addEventListener("keydown", handleShortcut));
onBeforeUnmount(() => window.removeEventListener("keydown", handleShortcut));

defineExpose({
  showRight: () => {
    if (!rightDocked.value) right.toggle();
  },
  widenRight: right.widen,
});
</script>

<template>
  <div class="shell" data-tauri-drag-region>
    <SidePanel
      ref="leftPanel"
      side="left"
      label="Left sidebar"
      :host="left.host"
      :open="leftOpen"
      :floating="leftFloating"
      :width="leftWidth"
      @pointerenter="left.enter"
      @pointerleave="left.leave"
      @drag="drag('left', $event)"
      @drop="drop"
      @resize="left.resize"
      @reset-width="left.resetWidth"
    >
      <div class="panel-header" :class="{ 'beside-window-controls': isMac }" data-tauri-drag-region>
        <slot name="left-header" :is-open="leftOpen" />
      </div>
      <div class="panel-body"><slot name="left" :is-open="leftOpen" /></div>
      <div class="panel-footer"><SidebarFooter v-model:active-view="activeView" :is-open="leftOpen" /></div>
    </SidePanel>

    <div ref="frame" class="frame" />
    <main ref="center" class="center">
      <slot />
      <div class="drag-strip" data-tauri-drag-region />
      <div class="center-footer" data-glide="center">
        <BottomBar
          v-model:active-view="activeView"
          :left-open="leftDocked"
          :right-open="rightDocked"
          :shortcuts="shortcuts"
          :chat="chat"
          @toggle-left="left.toggle"
          @toggle-right="right.toggle"
          @open-chat="emit('openChat', $event)"
        />
      </div>
    </main>

    <SidePanel
      ref="rightPanel"
      side="right"
      label="Right sidebar"
      :host="right.host"
      :open="rightOpen"
      :floating="rightFloating"
      :width="rightWidth"
      @pointerenter="right.enter"
      @pointerleave="right.leave"
      @drag="drag('right', $event)"
      @drop="drop"
      @resize="right.resize"
      @reset-width="right.resetWidth"
    >
      <div class="panel-apps"><slot name="right" :is-open="rightOpen" /></div>
    </SidePanel>

    <!-- A closed sidebar opens when the pointer reaches its edge of the window. -->
    <div v-if="!leftOpen" class="edge-zone left" aria-hidden="true" @pointerenter="left.show" />
    <div v-if="!rightOpen" class="edge-zone right" aria-hidden="true" @pointerenter="right.show" />
  </div>
</template>

<style scoped>
.shell {
  position: relative;
  display: flex;
  height: 100%;
  padding-block: var(--space-2);
  /* Not `hidden`: a hidden box can still be scrolled by scrollIntoView, such as
     when a closed sidebar's file row asks to be shown. */
  overflow: clip;
}

.edge-zone {
  position: absolute;
  inset-block: 0;
  z-index: 30;
  width: var(--space-3);
}

.edge-zone.left {
  left: 0;
}

.edge-zone.right {
  right: 0;
}

.panel-header {
  display: flex;
  align-items: center;
  height: var(--header-height);
  padding-inline: var(--space-4);
}

.panel-header.beside-window-controls {
  /* The name stays level with the buttons, below the padding of the shell. */
  height: calc(2 * (var(--window-controls-middle) - var(--space-2)));
  padding-left: var(--window-controls-width);
}

.panel-body {
  flex: 1;
  min-height: 0;
  /* Always has the place of the thin scrollbar, so that the width stays still when the
     list grows. WebKit would keep 17px for it with `scrollbar-gutter`. */
  overflow-y: scroll;
}

/* Each app scrolls by itself. */
.panel-apps {
  flex: 1;
  min-height: 0;
}

/* The shell already keeps this distance below, so both edges are as close. */
.panel-footer {
  padding-inline: var(--space-2);
}

/* What is seen of the center, apart from the view, so that it can change its size for free. */
.frame {
  position: absolute;
  inset-block: var(--space-2);
  border: 1px solid var(--border-default);
  border-radius: var(--radius-large);
  background: var(--bg-panel);
  box-shadow: var(--shadow-panel);
}

.center {
  position: relative;
  flex: 1;
  min-width: 0;
  /* The place of the line of the frame. */
  border: 1px solid transparent;
  border-radius: var(--radius-large);
  overflow: clip;
}

/* What stands in the middle moves within the frame, which is wider now. */
.center.moving {
  overflow: visible;
  will-change: transform;
}

/* With the gap above it, keeps the window movable while a view fills the
   whole center. No higher than the padding of the terminal. */
.drag-strip {
  position: absolute;
  inset: 0 0 auto;
  z-index: 20;
  height: var(--space-1);
}

.center-footer {
  position: absolute;
  container: center / inline-size;
  inset: auto 0 0;
  z-index: 20;
  display: flex;
  justify-content: center;
  padding: var(--space-3);
  pointer-events: none; /* The view stays usable beside the bar. */
}

.center-footer > * {
  pointer-events: auto;
}
</style>
