<script setup lang="ts">
import { storeToRefs } from "pinia";
import { CircleArrowUp } from "reicon-vue";
import { useUpdatesStore } from "./updates-store";

/** Small, in the bottom bar, because that is there in every view. */
const emit = defineEmits<{ open: [] }>();

const updates = useUpdatesStore();
const { news } = storeToRefs(updates);

function open() {
  updates.isWanted = true;
  emit("open");
}
</script>

<template>
  <!-- It is always there, so that a screen reader tells what comes into it. -->
  <div class="notice" role="status">
    <Transition name="notice">
      <button
        v-if="news"
        type="button"
        class="open"
        :title="`KrakenCode ${news.version} is available`"
        :aria-label="`Update to KrakenCode ${news.version}`"
        @click="open"
      >
        <CircleArrowUp :size="14" aria-hidden="true" />
        <span class="label">Update</span>
      </button>
    </Transition>
  </div>
</template>

<style scoped>
.notice {
  display: flex;
  flex: none;
}

.notice:empty {
  display: none;
}

.open {
  display: flex;
  align-items: center;
  gap: 6px;
  height: 28px;
  padding-inline: var(--space-2);
  border: 0;
  border-radius: var(--radius-medium);
  background: var(--bg-hover);
  color: var(--accent-text);
  font: inherit;
  font-size: var(--text-small);
  white-space: nowrap;
  transition: background-color var(--duration-fast) var(--ease-out);
}

.open:hover {
  background: var(--bg-selected);
}

.notice-enter-active,
.notice-leave-active {
  transition:
    opacity var(--duration-fast) var(--ease-out),
    transform var(--duration-fast) var(--ease-out);
}

.notice-enter-from,
.notice-leave-to {
  opacity: 0;
  transform: translateY(6px);
}

@container center (max-width: 456px) {
  .label {
    display: none;
  }
}
</style>
