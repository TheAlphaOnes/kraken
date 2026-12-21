<script setup lang="ts">
import { Add, Minus } from "reicon-vue";
import { FONT_SIZE, clampFontSize } from "../../lib/settings";
import IconButton from "../../ui/IconButton.vue";

const size = defineModel<number>({ required: true });
</script>

<template>
  <div class="stepper">
    <!-- What the size looks like. The view it belongs to is not on screen now. -->
    <span class="sample" :style="{ fontSize: `${size}px` }" aria-hidden="true">const</span>
    <IconButton
      small
      :icon="Minus"
      label="Smaller text"
      :disabled="size <= FONT_SIZE.min"
      @click="size = clampFontSize(size - 1)"
    />
    <output class="value">{{ size }}</output>
    <IconButton
      small
      :icon="Add"
      label="Larger text"
      :disabled="size >= FONT_SIZE.max"
      @click="size = clampFontSize(size + 1)"
    />
  </div>
</template>

<style scoped>
.stepper {
  display: flex;
  align-items: center;
}

.sample {
  margin-right: var(--space-4);
  color: var(--code-token-keyword);
  font-family: var(--font-mono);
  line-height: 28px;
}

.value {
  min-width: 32px;
  font-weight: 600;
  font-variant-numeric: tabular-nums;
  text-align: center;
}
</style>
