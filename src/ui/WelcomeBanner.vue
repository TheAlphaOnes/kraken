<script setup lang="ts">
import banner from "../assets/brand/banner.png";
</script>

<template>
  <img class="welcome-banner" :src="banner" alt="Kraken" draggable="false" />
</template>

<style scoped>
.welcome-banner {
  /* Not `min(420px, 100%)`: a centered grid would make its column as wide as the file, and the
     picture would stand at the left of it. The ratio keeps its place until it has loaded. */
  width: 420px;
  max-width: 100%;
  aspect-ratio: 747 / 500;
  opacity: 0.85;
}
</style>
