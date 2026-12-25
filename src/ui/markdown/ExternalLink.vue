<script setup lang="ts">
import { computed, inject } from "vue";
import { openUrl } from "@tauri-apps/plugin-opener";
import FileIcon from "../file-icons/FileIcon.vue";
import { OPEN_LOCAL, splitAddress } from "./local-links";

const { href } = defineProps<{ href: string }>();

// Model output is not trusted. Other schemes could open apps or files.
const isSafe = computed(() => /^(https?:\/\/|mailto:)/i.test(href));
/** `main.ts:12` only looks as if it had a scheme. */
const isLocal = computed(
  () => !href.startsWith("#") && (/^[^:]+:\d+(?:[-:]\d+)?$/.test(href) || !/^[a-z][a-z\d+.-]*:|^\/\//i.test(href)),
);
const openLocal = inject(OPEN_LOCAL, null);
/** The name of the file, for its icon. A folder has none. */
const file = computed(() => /[^/]+\.\w+$/.exec(splitAddress(href).path)?.[0]);

function open() {
  openUrl(href).catch((error: unknown) => console.error("Could not open the link.", error));
}
</script>

<template>
  <a v-if="isSafe" :href="href" :title="href" @click.prevent="open"><slot /></a>
  <a v-else-if="openLocal && isLocal" :href="href" :title="href" class="local" @click.prevent="openLocal(href)"
    ><FileIcon v-if="file" class="icon" :name="file" /><slot
  /></a>
  <span v-else><slot /></span>
</template>

<style scoped>
.icon {
  width: 14px;
  height: 14px;
  margin-right: 4px;
  vertical-align: -2px;
}
</style>
