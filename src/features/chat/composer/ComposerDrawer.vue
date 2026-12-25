<script setup lang="ts">
const { open } = defineProps<{ open: boolean }>();

defineOptions({ inheritAttrs: false });
</script>

<template>
  <Transition name="drawer">
    <!-- The message box finds it by `data-drawer`, to join its edge. -->
    <div v-if="open" v-bind="$attrs" class="drawer" data-drawer><slot /></div>
  </Transition>
</template>

<style scoped>
/* Opens out of the message box, as one surface with it. */
.drawer {
  position: absolute;
  inset: auto 0 100%;
  z-index: 10;
  border-radius: 16px 16px 0 0;
  background: var(--bg-root);
  clip-path: inset(0 round 16px 16px 0 0);
  overflow: hidden;
}

/* The color of the message box there. */
[data-beside] .drawer {
  background: var(--bg-panel);
}

/* The top edge moves, and stays round on the way. */
.drawer-enter-active {
  transition: clip-path 220ms var(--ease-out);
}

.drawer-leave-active {
  transition: clip-path 180ms var(--ease-out);
  pointer-events: none;
}

.drawer-enter-from,
.drawer-leave-to {
  clip-path: inset(100% 0 0 round 16px 16px 0 0);
}

@media (prefers-reduced-motion: reduce) {
  .drawer-enter-active,
  .drawer-leave-active {
    transition: opacity var(--duration-fast) var(--ease-out);
  }

  .drawer-enter-from,
  .drawer-leave-to {
    clip-path: inset(0);
    opacity: 0;
  }
}
</style>
