<script setup lang="ts">
import { openUrl } from "@tauri-apps/plugin-opener";

const { href } = defineProps<{ href: string }>();

// Model output is not trusted. Other schemes could open apps or files.
const isSafe = /^(https?:\/\/|mailto:)/i.test(href);

function open() {
  openUrl(href).catch((error: unknown) => console.error("Could not open the link.", error));
}
</script>

<template>
  <a v-if="isSafe" :href="href" :title="href" @click.prevent="open"><slot /></a>
  <span v-else><slot /></span>
</template>
