<script setup lang="ts">
import { inject, onBeforeUnmount, onMounted, shallowRef, useTemplateRef, watch } from "vue";
import type { IconComponent } from "reicon-vue";
import { useCover } from "./covers";
import { PANEL_HOST } from "./panel-host";

export interface MenuItem {
  label: string;
  icon?: IconComponent;
  shortcut?: string;
  /** It removes or deletes something. */
  isDanger?: boolean;
  /** What it does, where the label alone could be mistaken for another one. */
  note?: string;
  /** Why it cannot be chosen now. */
  reason?: string;
  /** Begins another group, with a line above it. */
  startsGroup?: boolean;
  run: () => void;
}

/** Mount it to open. The parent removes it on `close`. */
const { x, y, items, label, isAbove } = defineProps<{
  x: number;
  y: number;
  items: MenuItem[];
  label: string;
  /** `y` is its lower edge, for a button at the bottom. */
  isAbove?: boolean;
}>();

/** `cancelled`: closed by the keyboard, so the focus has to go back. */
const emit = defineEmits<{ close: [cancelled: boolean] }>();

const EDGE = 8;

const menu = useTemplateRef<HTMLElement>("menu");
useCover(menu);
const place = shallowRef({ left: x, top: y });

const options = () => [
  ...(menu.value?.querySelectorAll<HTMLElement>("[role=menuitem]:not([aria-disabled=true])") ?? []),
];

function choose(item: MenuItem) {
  if (item.reason) return;
  emit("close", false);
  item.run();
}

function handleKey(event: KeyboardEvent) {
  const list = options();
  const index = list.indexOf(document.activeElement as HTMLElement);
  if (event.key === "ArrowDown") list[(index + 1) % list.length]?.focus();
  else if (event.key === "ArrowUp") list[index <= 0 ? list.length - 1 : index - 1]?.focus();
  else if (event.key === "Home") list[0]?.focus();
  else if (event.key === "End") list[list.length - 1]?.focus();
  else if (event.key === "Escape" || event.key === "Tab") emit("close", true);
  else return;
  event.preventDefault();
  event.stopPropagation();
}

function closeOutside(event: Event) {
  if (!menu.value?.contains(event.target as Node)) emit("close", false);
}
const closeAlways = () => emit("close", false);

// The sidebar that it was opened from waits for it, and takes it along when it closes.
const host = inject(PANEL_HOST, null);
const release = host?.hold();
if (host) watch(host.isOpen, (isOpen) => !isOpen && closeAlways());

onMounted(() => {
  if (menu.value) {
    const { offsetWidth, offsetHeight } = menu.value;
    place.value = {
      left: Math.max(EDGE, Math.min(x, window.innerWidth - offsetWidth - EDGE)),
      top: Math.max(EDGE, Math.min(isAbove ? y - offsetHeight : y, window.innerHeight - offsetHeight - EDGE)),
    };
    menu.value.focus();
  }
  window.addEventListener("pointerdown", closeOutside, { capture: true });
  window.addEventListener("wheel", closeOutside, { capture: true, passive: true });
  window.addEventListener("resize", closeAlways);
  window.addEventListener("blur", closeAlways);
});
onBeforeUnmount(() => {
  release?.();
  window.removeEventListener("pointerdown", closeOutside, { capture: true });
  window.removeEventListener("wheel", closeOutside, { capture: true });
  window.removeEventListener("resize", closeAlways);
  window.removeEventListener("blur", closeAlways);
});
</script>

<template>
  <Teleport to="body">
    <div
      ref="menu"
      class="menu"
      role="menu"
      tabindex="-1"
      :aria-label="label"
      :style="{ left: `${place.left}px`, top: `${place.top}px` }"
      @keydown="handleKey"
      @contextmenu.prevent
    >
      <template v-for="(item, i) in items" :key="i">
        <div v-if="item.startsGroup && i > 0" class="separator" role="separator" />
        <button
          type="button"
          class="item"
          :class="{ danger: item.isDanger, off: item.reason }"
          :aria-disabled="item.reason ? 'true' : undefined"
          role="menuitem"
          tabindex="-1"
          @mouseenter="!item.reason && ($event.currentTarget as HTMLElement).focus()"
          @click="choose(item)"
        >
          <component :is="item.icon" v-if="item.icon" class="icon" :size="15" aria-hidden="true" />
          <span class="label">
            <span class="name">{{ item.label }}</span>
            <span v-if="item.reason ?? item.note" class="note">{{ item.reason ?? item.note }}</span>
          </span>
          <kbd v-if="item.shortcut" class="shortcut">{{ item.shortcut }}</kbd>
        </button>
      </template>
    </div>
  </Teleport>
</template>

<style scoped>
/* The items are inset by the padding, so their corners follow the menu's. */
.menu {
  --inset: 5px;

  position: fixed;
  z-index: 100;
  min-width: 200px;
  max-width: 340px;
  max-height: calc(100vh - 16px);
  overflow-y: auto;
  padding: var(--inset);
  border-radius: calc(var(--radius-medium) + var(--inset));
  outline: none;
  background: var(--bg-raised);
  box-shadow: var(--shadow-overlay);
  font-size: var(--text-small);
  user-select: none;
}

.item {
  display: flex;
  align-items: flex-start;
  gap: 10px;
  width: 100%;
  min-height: 30px;
  padding: 5px var(--space-2);
  border: 0;
  border-radius: var(--radius-medium);
  outline: none;
  background: none;
  color: var(--text-secondary);
  text-align: left;
  cursor: pointer;
}

.icon {
  flex: none;
  margin-top: 2px;
  color: var(--text-tertiary);
}

/* Pointing also moves the focus, so only one item is ever marked. */
.item:focus {
  background: var(--bg-hover);
  color: var(--text-primary);
}

.item:focus .icon {
  color: var(--text-secondary);
}

.danger,
.danger .icon,
.danger:focus,
.danger:focus .icon {
  color: var(--text-danger);
}

.danger:focus {
  background: var(--bg-danger);
}

.label {
  display: flex;
  flex: 1;
  flex-direction: column;
  gap: 1px;
  min-width: 0;
}

.name {
  overflow: hidden;
  line-height: 20px;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.shortcut {
  margin-left: var(--space-4);
  color: var(--text-tertiary);
  font-family: inherit;
  font-size: 12px;
  letter-spacing: 0.04em;
  line-height: 20px;
}

.item.off {
  color: var(--text-tertiary);
  cursor: default;
}

.item.off .icon {
  opacity: 0.75;
}

.note {
  color: var(--text-tertiary);
  font-size: 11px;
  line-height: 15px;
  white-space: normal;
}

.separator {
  height: 1px;
  margin: 4px 6px;
  background: var(--border-default);
}
</style>
