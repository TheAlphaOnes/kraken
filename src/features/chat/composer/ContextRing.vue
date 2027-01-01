<script setup lang="ts">
import { computed, useTemplateRef } from "vue";
import { tokenCount } from "../../../lib/token-count";
import type { Agent } from "../agents/agent";
import { NEARLY_USED, useLimitsStore } from "../agents/limits-store";
import type { Context } from "../chats-store";
import LimitMeter from "../LimitMeter.vue";
import { usePopup } from "../../../ui/use-popup";

const { agent, context } = defineProps<{
  agent: Agent;
  context?: Context;
  /** The agent has a command for it. */
  canSummarize: boolean;
}>();
const emit = defineEmits<{ close: []; openUsage: []; summarize: [] }>();

const RADIUS = 6.5;
const LENGTH = 2 * Math.PI * RADIUS;

const limits = useLimitsStore();
const root = useTemplateRef<HTMLElement>("root");
const { isOpen, open, leave, handleFocusOut } = usePopup(root, () => emit("close"));

/** Another agent starts with an empty memory. */
const own = computed(() => (context?.agent === agent.id ? context : undefined));
const percent = computed(() => {
  const { used, size } = own.value ?? {};
  return used && size ? Math.min(100, Math.max(1, Math.round((used / size) * 100))) : null;
});
const windows = computed(() => limits.windowsOf(agent));

const amount = computed(() => {
  if (!own.value) return "Shown after the next reply.";
  const used = tokenCount(own.value.used);
  return own.value.size ? `${used} of ${tokenCount(own.value.size)} tokens` : `${used} tokens`;
});
const label = computed(() => (percent.value === null ? "Context" : `Context: ${percent.value}% used`));

function show() {
  open();
  void limits.load(agent);
}
</script>

<template>
  <div ref="root" class="context" @focusout="handleFocusOut" @keydown.esc.prevent="leave">
    <button
      type="button"
      class="button"
      :class="{ near: (percent ?? 0) >= NEARLY_USED }"
      :aria-label="label"
      :title="label"
      :aria-expanded="isOpen"
      @click="isOpen ? leave() : show()"
    >
      <svg viewBox="0 0 16 16" width="16" height="16" aria-hidden="true">
        <circle class="track" cx="8" cy="8" :r="RADIUS" />
        <circle
          v-if="percent !== null"
          class="fill"
          data-progress
          cx="8"
          cy="8"
          :r="RADIUS"
          :stroke-dasharray="LENGTH"
          :stroke-dashoffset="LENGTH * (1 - percent / 100)"
        />
      </svg>
    </button>

    <Transition name="menu">
      <div v-if="isOpen" class="menu" role="group" aria-label="Context and limits">
        <section>
          <p class="line">
            <span>Context</span>
            <span v-if="percent !== null" class="value">{{ percent }}% used</span>
          </p>
          <p class="note">{{ amount }}</p>
          <button
            v-if="own && canSummarize"
            type="button"
            class="more"
            :title="`${agent.name} keeps a summary of what was said, and has room again. The chat stays as it is.`"
            @click="
              leave();
              emit('summarize');
            "
          >
            Summarize to make room
          </button>
        </section>
        <section v-if="windows.length > 0" class="limits">
          <p class="note">Limits of {{ agent.name }}</p>
          <LimitMeter v-for="window in windows" :key="window.id" :window="window" />
        </section>
        <p v-else-if="limits.isSilent(agent)" class="note">{{ agent.name }} tells no limits for your account.</p>
        <button type="button" class="more" @click="emit('openUsage')">Show all usage</button>
      </div>
    </Transition>
  </div>
</template>

<style scoped>
.context {
  position: relative;
  flex: none;
}

.button {
  display: grid;
  place-items: center;
  width: var(--control-size);
  height: var(--control-size);
  padding: 0;
  border: 0;
  border-radius: var(--radius-medium);
  background: none;
  color: var(--text-secondary);
  transition: background-color var(--duration-fast) var(--ease-out);
}

.button:hover,
.button[aria-expanded="true"] {
  background: var(--bg-hover);
}

.near {
  color: var(--text-danger);
}

circle {
  fill: none;
  stroke-width: 2;
}

.track {
  stroke: var(--bg-selected);
}

/* Starts at the top. */
.fill {
  stroke: currentColor;
  stroke-linecap: round;
  transform: rotate(-90deg);
  transform-origin: center;
  transition: stroke-dashoffset 280ms var(--ease-out);
}

.menu {
  position: absolute;
  right: 0;
  bottom: calc(100% + var(--space-2));
  z-index: 10;
  display: grid;
  gap: var(--space-4);
  width: 260px;
  padding: var(--space-3);
  border-radius: var(--radius-large);
  background: var(--bg-raised);
  box-shadow: var(--shadow-overlay);
  font-size: var(--text-small);
  line-height: 18px;
}

.menu-enter-active,
.menu-leave-active {
  transform-origin: bottom right;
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

.line,
.note {
  margin: 0;
}

.line {
  display: flex;
  justify-content: space-between;
}

.value {
  color: var(--text-secondary);
  font-variant-numeric: tabular-nums;
}

.note {
  color: var(--text-tertiary);
  font-size: 12px;
}

.limits {
  display: grid;
  gap: var(--space-3);
}

.more {
  justify-self: start;
  padding: 0;
  border: 0;
  border-radius: var(--radius-small);
  background: none;
  color: var(--text-secondary);
}

.more:hover {
  color: var(--text-primary);
}

/* In the sidebar, the menu is as wide as the message box, so that it is never cut off. */
@container center (max-width: 396px) {
  .context {
    position: static;
  }

  .menu {
    inset: auto 0 calc(100% + var(--space-2));
    width: auto;
  }
}
</style>
