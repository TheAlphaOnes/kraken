<script setup lang="ts">
import { computed, useTemplateRef, watch } from "vue";
import IconButton from "../../ui/IconButton.vue";
import { GLIDE, glide } from "../../ui/motion";
import { useCssMotionValue } from "../../ui/motion-css";
import { VIEWS, type ViewId } from "../views";

const activeView = defineModel<ViewId>({ required: true });
const activeIndex = computed(() => VIEWS.findIndex((view) => view.id === activeView.value));

const highlight = useTemplateRef<HTMLElement>("highlight");
const start = useCssMotionValue(highlight, "--start", Math.max(0, activeIndex.value));
const end = useCssMotionValue(highlight, "--end", Math.max(0, activeIndex.value));

// The front edge leaves first and the back edge follows, so the highlight
// stretches across the icons between the two views.
watch(activeIndex, (next, previous) => {
  if (next < 0) return; // Usage and settings have no button here. The highlight fades out.
  if (previous < 0) {
    start.jump(next);
    end.jump(next);
    return;
  }
  const [front, back] = next > previous ? [end, start] : [start, end];
  glide(front, next, GLIDE.fast);
  glide(back, next, GLIDE.quick);
});
</script>

<template>
  <nav class="view-switcher" aria-label="Views">
    <span ref="highlight" class="highlight" :class="{ unused: activeIndex < 0 }" aria-hidden="true" />
    <IconButton
      v-for="view in VIEWS"
      :key="view.id"
      :icon="view.icon"
      :label="view.label"
      :shortcut="view.shortcut"
      :selected="view.id === activeView"
      :aria-current="view.id === activeView ? 'page' : undefined"
      @click="activeView = view.id"
    />
  </nav>
</template>

<style scoped>
.view-switcher {
  position: relative;
  display: flex;
  gap: var(--space-1);
}

/* Covers the whole tray. The clip shows only the part between the two edges. */
.highlight {
  --step: calc(var(--control-size) + var(--space-1));
  position: absolute;
  inset: 0;
  background: var(--bg-selected);
  clip-path: inset(
    0 calc(100% - var(--control-size) - var(--end) * var(--step)) 0
      calc(var(--start) * var(--step)) round var(--radius-medium)
  );
  transition: opacity var(--duration-fast) var(--ease-out);
}

.unused {
  opacity: 0;
}
</style>
