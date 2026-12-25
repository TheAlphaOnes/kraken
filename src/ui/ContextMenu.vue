<script setup lang="ts">
import { onBeforeUnmount, onMounted, shallowRef, useTemplateRef } from "vue";
import type { IconComponent } from "reicon-vue";
import { useCover } from "./covers";

export interface MenuItem {
  label: string;
  icon?: IconComponent;
  shortcut?: string;
  /** It removes or deletes something. */
  isDanger?: boolean;
  /** Why it cannot be chosen now. */
  reason?: string;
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

const options = () => [...(menu.value?.querySelectorAll<HTMLElement>("[role=menuitem]") ?? [])];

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
      <button
        v-for="(item, i) in items"
        :key="i"
        type="button"
        class="item"
        :class="{ danger: item.isDanger, off: item.reason }"
        :aria-disabled="item.reason ? 'true' : undefined"
        role="menuitem"
        tabindex="-1"
        @mouseenter="($event.currentTarget as HTMLElement).focus()"
        @click="choose(item)"
      >
        <component :is="item.icon" v-if="item.icon" class="icon" :size="15" aria-hidden="true" />
        <span class="label"
          >{{ item.label }}<span v-if="item.reason" class="reason">{{ item.reason }}</span></span
        >
        <kbd v-if="item.shortcut" class="shortcut">{{ item.shortcut }}</kbd>
      </button>
    </div>
  </Teleport>
</template>

<style scoped>
/* The items are inset by the padding, so their corners follow the menu's. */
.menu {
  --inset: 4px;

  position: fixed;
  z-index: 100;
  min-width: 184px;
  max-width: 320px;
  max-height: calc(100vh - 16px);
  overflow-y: auto;
  padding: var(--inset);
  border-radius: calc(var(--radius-small) + var(--inset));
  outline: none;
  background: var(--bg-raised);
  box-shadow: var(--shadow-overlay);
  font-size: var(--text-small);
}

.item {
  display: flex;
  align-items: center;
  gap: var(--space-2);
  width: 100%;
  min-height: 28px;
  padding: 0 var(--space-2);
  border: 0;
  border-radius: var(--radius-small);
  outline: none;
  background: none;
  color: var(--text-secondary);
  text-align: left;
}

.icon {
  flex: none;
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

.label {
  flex: 1;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.shortcut {
  margin-left: var(--space-4);
  color: var(--text-tertiary);
  font-family: inherit;
  font-size: 12px;
  letter-spacing: 0.04em;
}

.item.off,
.item.off:focus {
  color: var(--text-tertiary);
}

.reason {
  display: block;
  margin-bottom: var(--space-1);
  font-size: 12px;
}
</style>
