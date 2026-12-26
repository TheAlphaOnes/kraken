<script setup lang="ts">
import { onBeforeUnmount, onMounted } from "vue";
import banner from "../../assets/brand/kraken.png";
import { hasMainModifier, isMac, shortcutLabel } from "../../lib/platform";
import { VIEWS, type ViewId } from "../views";
import BottomBar from "./BottomBar.vue";
import SidebarFooter from "./SidebarFooter.vue";
import SidePanel from "./SidePanel.vue";
import { useSidePanel } from "./side-panel";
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
const { open: leftOpen, width: leftWidth } = left;
const { open: rightOpen, width: rightWidth } = right;

// The window buttons belong to the left sidebar, so they leave with it.
useWindowControls(leftOpen);

const shortcuts = { left: shortcutLabel("B"), right: shortcutLabel("B", { alt: true }) };
const viewShortcuts = new Map(VIEWS.map((view, index) => [`Digit${index + 1}`, view.id]));

function handleShortcut(event: KeyboardEvent) {
  if (event.defaultPrevented) return;
  // `code`, because Option changes `key` on macOS.
  if (hasMainModifier(event) && event.code === "Comma") {
    event.preventDefault();
    activeView.value = "settings";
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
    if (!rightOpen.value) right.toggle();
  },
});
</script>

<template>
  <div class="shell" data-tauri-drag-region>
    <SidePanel
      side="left"
      label="Left sidebar"
      :open="leftOpen"
      :width="leftWidth"
      @pointerenter="left.enter"
      @pointerleave="left.leave"
      @resize="left.resize"
      @reset-width="left.resetWidth"
    >
      <div class="panel-header" :class="{ 'beside-window-controls': isMac }" data-tauri-drag-region>
        <slot name="left-header" :is-open="leftOpen" />
      </div>
      <div class="panel-body"><slot name="left" :is-open="leftOpen" /></div>
      <div class="panel-footer"><SidebarFooter v-model:active-view="activeView" :is-open="leftOpen" /></div>
    </SidePanel>

    <main class="center">
      <slot />
      <div class="drag-strip" data-tauri-drag-region />
      <div class="center-footer">
        <BottomBar
          v-model:active-view="activeView"
          :left-open="leftOpen"
          :right-open="rightOpen"
          :shortcuts="shortcuts"
          :chat="chat"
          @toggle-left="left.toggle"
          @toggle-right="right.toggle"
          @open-chat="emit('openChat', $event)"
        />
      </div>
    </main>

    <SidePanel
      side="right"
      label="Right sidebar"
      :open="rightOpen"
      :width="rightWidth"
      @pointerenter="right.enter"
      @pointerleave="right.leave"
      @resize="right.resize"
      @reset-width="right.resetWidth"
    >
      <div class="ghost" aria-hidden="true">
        <img :src="banner" alt="" draggable="false" />
      </div>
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

/* The bottom-right tentacles, faint behind the panel's content. */
.ghost {
  position: absolute;
  inset: 0;
  z-index: -1;
  overflow: hidden;
  pointer-events: none;
  -webkit-mask-image: radial-gradient(110% 100% at 100% 100%, #000 25%, transparent 70%);
  mask-image: radial-gradient(110% 100% at 100% 100%, #000 25%, transparent 70%);
}

.ghost img {
  position: absolute;
  right: 0;
  bottom: 0;
  width: 100%;
  max-width: none;
  opacity: 0.24;
}

/* The shell already keeps this distance below, so both edges are as close. */
.panel-footer {
  padding-inline: var(--space-2);
}

.center {
  position: relative;
  flex: 1;
  container: center / inline-size;
  min-width: 0;
  border: 1px solid var(--border-default);
  border-radius: var(--radius-large);
  background: var(--bg-panel);
  box-shadow: var(--shadow-panel);
  overflow: clip;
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
