<script setup lang="ts">
import { storeToRefs } from "pinia";
import { onBeforeUnmount, useTemplateRef, watch } from "vue";
import { useSettingsStore, type CatPlace } from "../../lib/settings";
import { usePetStore } from "./pet-store";

/** The free room of a line, where the cat can stand. It takes nothing from the others in the line. */
const { place, drop = 2 } = defineProps<{
  place: CatPlace;
  /** How far the floor is below this. The drawings have two empty lines below the feet. */
  drop?: number;
}>();

const { cat } = storeToRefs(useSettingsStore());
const store = usePetStore();
const { isCarried, target } = storeToRefs(store);
const strip = useTemplateRef<HTMLElement>("strip");

let own: HTMLElement | null = null;
function leave() {
  observer.disconnect();
  // The one of the next chat can be there already.
  if (own && store.perches.get(place)?.element === own) {
    store.last.set(place, own.getBoundingClientRect());
    store.perches.delete(place);
  }
  own = null;
}
const observer = new ResizeObserver(([entry]) => {
  if (own) store.perches.set(place, { element: own, room: entry.contentRect.width, drop });
});
watch(
  strip,
  (element) => {
    leave();
    own = element;
    if (element) observer.observe(element);
  },
  { flush: "post" },
);
onBeforeUnmount(leave);
</script>

<template>
  <div
    v-if="cat"
    ref="strip"
    class="strip"
    :class="{ offered: isCarried, target: isCarried && target === place }"
    :style="{ '--drop': `${drop}px` }"
  />
</template>

<style scoped>
.strip {
  position: relative;
  flex: 1 1 0;
  align-self: stretch;
  min-width: 0;
  /* As high as the line, so that the cat fits also when nothing else is in it. */
  min-height: 28px;
}

/* While the user carries the cat, a line shows where it can stand. */
.strip::after {
  content: "";
  position: absolute;
  inset: auto 0 calc(2px - var(--drop));
  height: 2px;
  border-radius: 1px;
  background: var(--border-strong);
  opacity: 0;
  pointer-events: none;
  transition:
    opacity var(--duration-fast) var(--ease-out),
    background-color var(--duration-fast) var(--ease-out);
}

.offered::after {
  opacity: 1;
}

.target::after {
  background: var(--accent-text);
}
</style>
