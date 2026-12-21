<script setup lang="ts">
const on = defineModel<boolean>({ required: true });
</script>

<template>
  <button type="button" role="switch" class="switch" :aria-checked="on" @click="on = !on">
    <span class="thumb" aria-hidden="true" />
  </button>
</template>

<style scoped>
.switch {
  position: relative;
  width: 32px;
  height: 18px;
  padding: 0;
  border: 0;
  border-radius: 9px;
  background: var(--border-strong);
  transition: background-color var(--duration-fast) var(--ease-out);
}

.switch::after {
  content: "";
  position: absolute;
  inset: calc((18px - var(--hit-target)) / 2) -2px;
}

.thumb {
  position: absolute;
  top: 2px;
  left: 2px;
  width: 14px;
  height: 14px;
  border-radius: 50%;
  background: var(--text-primary);
  transition:
    background-color var(--duration-fast) var(--ease-out),
    transform var(--duration-fast) var(--ease-out);
}

.switch[aria-checked="true"] {
  background: var(--accent);
}

.switch[aria-checked="true"] .thumb {
  background: var(--text-on-accent);
  transform: translateX(14px);
}
</style>
