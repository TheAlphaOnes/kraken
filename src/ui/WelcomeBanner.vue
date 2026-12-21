<script setup lang="ts">
import banner from "../assets/brand/banner.png";
</script>

<template>
  <img class="welcome-banner" :src="banner" alt="Kraken" draggable="false" />
</template>

<style scoped>
.welcome-banner {
  width: min(420px, 100%);
  opacity: 0.85;
}
</style>
