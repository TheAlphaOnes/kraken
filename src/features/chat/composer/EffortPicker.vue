<script setup lang="ts">
import { computed, nextTick, shallowRef, useId, useTemplateRef } from "vue";
import { Check } from "reicon-vue";
import { useAgentsStore, type Setup } from "../agents/agents-store";
import { effortLabel } from "../agents/effort";
import PickerButton from "./PickerButton.vue";
import { usePopup } from "../../../ui/use-popup";

const { setup } = defineProps<{ setup: Setup }>();
const emit = defineEmits<{ close: []; change: [setup: Setup] }>();

const agents = useAgentsStore();
const id = useId();
const root = useTemplateRef<HTMLElement>("root");
const list = useTemplateRef<HTMLElement>("list");
const activeIndex = shallowRef(0);

const { isOpen, open, leave, handleFocusOut } = usePopup(root, () => emit("close"));

const model = computed(() => agents.modelFor(setup));
/** Null is the model's own default. */
const chosen = computed(() => setup.model?.effort ?? model.value?.defaultEffort ?? null);
const label = computed(() => (chosen.value ? effortLabel(chosen.value) : "Default effort"));

const options = computed(() => {
  if (!model.value || model.value.efforts.length === 0) return [];
  return [
    // Only needed when the agent does not say which one the default is.
    ...(model.value.defaultEffort ? [] : [{ value: null, label: "Default" }]),
    ...model.value.efforts.map((value) => ({
      value,
      label: effortLabel(value),
    })),
  ];
});

const note = computed(() => {
  const agent = agents.agentOf(setup);
  const listing = agents.listingOf(agent);
  if (listing.type === "loading") return "Loading…";
  if (listing.type === "failed") return listing.message;
  if (listing.type !== "ready") return `${agent.name} is not ready. Open the model list to see why.`;
  return model.value ? "This model has no effort levels." : "Choose a model first.";
});

async function show() {
  open();
  agents.loadListings();
  activeIndex.value = Math.max(
    0,
    options.value.findIndex(({ value }) => value === chosen.value),
  );
  await nextTick();
  list.value?.focus();
}

function choose(value: string | null) {
  if (model.value) emit("change", agents.withEffort(setup, model.value, value));
  leave();
}

function handleKey(event: KeyboardEvent) {
  const count = options.value.length;
  const step = event.key === "ArrowDown" ? 1 : event.key === "ArrowUp" ? -1 : 0;
  const option = options.value[activeIndex.value];
  if (step !== 0 && count > 0) activeIndex.value = (activeIndex.value + step + count) % count;
  else if ((event.key === "Enter" || event.key === " ") && option) choose(option.value);
  else return;
  event.preventDefault();
}
defineExpose({ show });
</script>

<template>
  <div ref="root" class="picker" @focusout="handleFocusOut" @keydown.esc.prevent="leave">
    <PickerButton
      class="button"
      :label="`Reasoning effort: ${label}`"
      :is-open="isOpen"
      aria-haspopup="listbox"
      title="More effort gives better answers, but takes longer and uses more of your plan"
      @click="isOpen ? leave() : show()"
    >
      <span class="chosen">{{ label }}</span>
    </PickerButton>

    <Transition name="menu">
      <div
        v-if="isOpen"
        ref="list"
        class="menu"
        role="listbox"
        tabindex="-1"
        aria-label="Reasoning effort"
        :aria-activedescendant="options.length > 0 ? `${id}-${activeIndex}` : undefined"
        @keydown="handleKey"
      >
        <div
          v-for="(option, i) in options"
          :id="`${id}-${i}`"
          :key="option.label"
          class="option"
          :class="{ active: i === activeIndex }"
          role="option"
          :aria-selected="option.value === chosen"
          @mousemove="activeIndex = i"
          @click="choose(option.value)"
        >
          {{ option.label }}
          <Check v-if="option.value === chosen" class="check" :size="14" aria-hidden="true" />
        </div>
        <p v-if="options.length === 0" class="note">{{ note }}</p>
      </div>
    </Transition>
  </div>
</template>

<style scoped>
.chosen {
  overflow: hidden;
  text-overflow: ellipsis;
}

.picker {
  position: relative;
  flex: none;
}

.button {
  color: var(--text-secondary);
}

.menu {
  position: absolute;
  bottom: calc(100% + var(--space-2));
  left: 0;
  z-index: 10;
  width: 180px;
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
  height: 32px;
  padding-inline: var(--space-2);
  border-radius: var(--radius-medium);
}

.option.active {
  background: var(--bg-hover);
}

.check {
  color: var(--accent-text);
}

.note {
  margin: 0;
  padding: var(--space-1) var(--space-2);
  color: var(--text-secondary);
}

/* In the sidebar, the menu is as wide as the message box, so that it is never cut off. */
@container center (max-width: 420px) {
  .picker {
    position: static;
  }

  .menu {
    inset: auto 0 calc(100% + var(--space-2));
    width: auto;
  }
}
</style>
