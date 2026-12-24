<script setup lang="ts">
import { inject } from "vue";
import { openUrl } from "@tauri-apps/plugin-opener";
import { OPEN_LOCAL } from "./local-links";

const { href } = defineProps<{ href: string }>();

// Model output is not trusted. Other schemes could open apps or files.
const isSafe = /^(https?:\/\/|mailto:)/i.test(href);
/** `main.ts:12` only looks as if it had a scheme. */
const isLocal =
  !href.startsWith("#") && (/^[^:]+:\d+(?:[-:]\d+)?$/.test(href) || !/^[a-z][a-z\d+.-]*:|^\/\//i.test(href));
const openLocal = isLocal ? inject(OPEN_LOCAL, null) : null;

function open() {
  openUrl(href).catch((error: unknown) => console.error("Could not open the link.", error));
}
</script>

<template>
  <a v-if="isSafe" :href="href" :title="href" @click.prevent="open"><slot /></a>
  <a v-else-if="openLocal" :href="href" :title="href" @click.prevent="openLocal(href)"><slot /></a>
  <span v-else><slot /></span>
</template>
