<script setup lang="ts">
import { computed, shallowRef, watch } from "vue";
import { AnimatePresence, motion, useReducedMotion } from "motion-v";
import { useSettingsStore } from "../lib/settings";
import { GLIDE } from "../ui/motion";
import { VIEWS, type ViewId } from "./views";

const { view } = defineProps<{ view: ViewId }>();

const settings = useSettingsStore();
// Reduced motion keeps the fade and drops the movement. The setting turns it all off.
const reducedMotion = useReducedMotion();
const isInstant = computed(() => !settings.animations);
const travel = () => (reducedMotion.value ? 0 : 24);

const position = computed(() => VIEWS.findIndex(({ id }) => id === view));
/** 1 when the new view sits to the right in the bottom bar, -1 to the left. */
const direction = shallowRef(1);
watch(
  position,
  (next, previous) => {
    direction.value = next > previous ? 1 : -1;
  },
  { flush: "sync" },
);

// The views move the same way as the highlight in the bottom bar.
const variants = computed(() => {
  if (isInstant.value) {
    return {
      enter: { opacity: 1, x: 0 },
      shown: { opacity: 1, x: 0, transition: { duration: 0 } },
      leave: { opacity: 1, x: 0, transition: { duration: 0 } },
    } as const;
  }
  return {
    enter: (from: number) => ({ opacity: 0, x: from * travel() }),
    shown: {
      opacity: 1,
      x: 0,
      transition: { type: "spring", bounce: 0, visualDuration: GLIDE.standard },
    },
    leave: (toward: number) => ({
      opacity: 0,
      x: toward * -travel(),
      transition: { type: "spring", bounce: 0, visualDuration: GLIDE.fast },
    }),
  } as const;
});
</script>

<template>
  <AnimatePresence :initial="false" :custom="direction">
    <motion.div
      :key="view"
      class="view"
      :custom="direction"
      :variants="variants"
      initial="enter"
      animate="shown"
      exit="leave"
    >
      <slot />
    </motion.div>
  </AnimatePresence>
</template>

<style scoped>
.view {
  position: absolute;
  inset: 0;
}
</style>
