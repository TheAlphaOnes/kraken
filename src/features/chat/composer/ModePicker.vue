<script setup lang="ts">
import { computed, nextTick, shallowRef, useId, useTemplateRef } from "vue";
import { Check, ShieldCheck, TriangleWarning } from "reicon-vue";
import type { Mode } from "../agents/agent";
import { useAgentsStore, type Setup } from "../agents/agents-store";
import PickerButton from "./PickerButton.vue";
import { usePopup } from "../../../ui/use-popup";

/** How much the agent may do without asking. The modes are those of the agent. */
const { setup } = defineProps<{ setup: Setup }>();
const emit = defineEmits<{ close: []; change: [setup: Setup] }>();

const agents = useAgentsStore();
const id = useId();
const root = useTemplateRef<HTMLElement>("root");
const list = useTemplateRef<HTMLElement>("list");
const activeIndex = shallowRef(0);

const { isOpen, open, leave, handleFocusOut } = usePopup(root, () => emit("close"));

const agent = computed(() => agents.agentOf(setup));
const listing = computed(() => agents.listingOf(agent.value));
const options = computed(() => (listing.value.type === "ready" ? listing.value.modes : []));
const chosen = computed(() => agents.modeFor(setup));
const label = computed(() => chosen.value?.name ?? "Permissions");

const note = computed(() => {
  if (listing.value.type === "loading") return "Loading…";
  if (listing.value.type === "failed") return listing.value.message;
  if (listing.value.type !== "ready") return `${agent.value.name} is not ready. Open the model list to see why.`;
  return `${agent.value.name} has no permission modes.`;
});

async function show() {
  open();
  agents.loadListings();
  activeIndex.value = Math.max(
    0,
    options.value.findIndex((mode) => mode === chosen.value),
  );
  await nextTick();
  list.value?.focus();
}

function choose(mode: Mode) {
  emit("change", agents.withMode(setup, mode));
  leave();
}

function handleKey(event: KeyboardEvent) {
  const count = options.value.length;
  const step = event.key === "ArrowDown" ? 1 : event.key === "ArrowUp" ? -1 : 0;
  const option = options.value[activeIndex.value];
  if (step !== 0 && count > 0) activeIndex.value = (activeIndex.value + step + count) % count;
  else if ((event.key === "Enter" || event.key === " ") && option) choose(option);
  else return;
  event.preventDefault();
}
defineExpose({ show });
</script>

<template>
  <div ref="root" class="picker" @focusout="handleFocusOut" @keydown.esc.prevent="leave">
    <PickerButton
      class="button"
      :class="{ risky: chosen?.isRisky }"
      :label="`Permissions: ${label}`"
      :is-open="isOpen"
      aria-haspopup="listbox"
      :title="chosen?.description"
      @click="isOpen ? leave() : show()"
    >
      <component :is="chosen?.isRisky ? TriangleWarning : ShieldCheck" :size="14" aria-hidden="true" />
      <span class="chosen">{{ label }}</span>
    </PickerButton>

    <Transition name="menu">
      <div
        v-if="isOpen"
        ref="list"
        class="menu"
        role="listbox"
        tabindex="-1"
        aria-label="Permissions"
        :aria-activedescendant="options.length > 0 ? `${id}-${activeIndex}` : undefined"
        @keydown="handleKey"
      >
        <div
          v-for="(option, i) in options"
          :id="`${id}-${i}`"
          :key="option.id"
          class="option"
          :class="{ active: i === activeIndex, risky: option.isRisky }"
          role="option"
          :aria-selected="option === chosen"
          @mousemove="activeIndex = i"
          @click="choose(option)"
        >
          <span class="text">
            <span class="name">{{ option.name }}</span>
            <span class="description">{{ option.description }}</span>
          </span>
          <Check v-if="option === chosen" class="check" :size="14" aria-hidden="true" />
        </div>
        <p v-if="options.length === 0" class="note">{{ note }}</p>
      </div>
    </Transition>
  </div>
</template>

<style scoped>
.picker {
  position: relative;
  flex: none;
}

.button {
  color: var(--text-secondary);
}

.button.risky,
.option.risky .name {
  color: var(--text-danger);
}

.menu {
  position: absolute;
  bottom: calc(100% + var(--space-2));
  left: 0;
  z-index: 10;
  width: 280px;
  padding: var(--space-1);
  border-radius: var(--radius-large);
  outline: none;
  background: var(--bg-raised);
  box-shadow: var(--shadow-overlay);
  font-size: var(--text-small);
}

.menu-enter-active,
.menu-leave-active {
  transform-origin: bottom left;
  transition:
    opacity var(--duration-fast) var(--ease-out),
    transform var(--duration-fast) var(--ease-out);
}

.menu-leave-active {
  pointer-events: none;
}

.menu-enter-from,
.menu-leave-to {
  opacity: 0;
  transform: translateY(4px) scale(0.98);
}

.option {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: var(--space-2);
  padding: var(--space-2);
  border-radius: var(--radius-medium);
}

.option.active {
  background: var(--bg-hover);
}

.text {
  display: grid;
  gap: 2px;
  min-width: 0;
}

.description {
  color: var(--text-secondary);
}

.check {
  flex: none;
  color: var(--accent-text);
}

.note {
  margin: 0;
  padding: var(--space-1) var(--space-2);
  color: var(--text-secondary);
}

/* In the sidebar, the icon and the title have to do, and the menu is as wide as the message box. */
@container center (max-width: 420px) {
  .chosen {
    display: none;
  }

  .picker {
    position: static;
  }

  .menu {
    inset: auto 0 calc(100% + var(--space-2));
    width: auto;
  }
}
</style>
