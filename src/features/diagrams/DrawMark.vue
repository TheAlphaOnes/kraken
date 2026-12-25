<script setup lang="ts">
/** A small picture of what a choice draws. No icon shows these. */
const PATHS = {
  rectangle: "M4 5.5h12a1.5 1.5 0 0 1 1.5 1.5v6a1.5 1.5 0 0 1-1.5 1.5H4A1.5 1.5 0 0 1 2.5 13V7A1.5 1.5 0 0 1 4 5.5Z",
  ellipse: "M10 4c4.4 0 7.5 2.6 7.5 6s-3.1 6-7.5 6-7.5-2.6-7.5-6S5.6 4 10 4Z",
  diamond: "m10 3 7.5 7-7.5 7-7.5-7Z",
  line: "M4 16 16 4",
  sharp: "M4 16 16 4M9 4h7v7",
  round: "M3.5 16C4 9.5 8 6.5 15.5 6.5M12 3l3.8 3.5L12 10",
  elbow: "M3.5 15.5H10v-9h6M13 3.5l3 3-3 3",
  thin: "M3 10h14",
  medium: "M3 10h14",
  bold: "M3 10h14",
  solid: "M3 10h14",
  dashed: "M3 10h3M8.5 10h3M14 10h3",
  dotted: "M3.5 10v.01M7.8 10v.01M12.2 10v.01M16.5 10v.01",
};
const WIDTHS: Partial<Record<keyof typeof PATHS, number>> = { thin: 1, medium: 2, bold: 3.5, dotted: 2 };

const { name } = defineProps<{ name: keyof typeof PATHS }>();
</script>

<template>
  <svg
    viewBox="0 0 20 20"
    width="18"
    height="18"
    fill="none"
    stroke="currentColor"
    :stroke-width="WIDTHS[name] ?? 1.5"
    stroke-linecap="round"
    stroke-linejoin="round"
    aria-hidden="true"
  >
    <path :d="PATHS[name]" />
  </svg>
</template>
