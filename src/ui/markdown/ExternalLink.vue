<script setup lang="ts">
import { computed, inject, onBeforeUnmount, shallowRef, useTemplateRef } from "vue";
import { Github } from "reicon-vue";
import { openUrl } from "@tauri-apps/plugin-opener";
import { hasMainModifier } from "../../lib/platform";
import FileIcon from "../file-icons/FileIcon.vue";
import { GITHUB_HELP, githubLink } from "./github-links";
import { OPEN_LOCAL, splitAddress } from "./local-links";

const { href, isBare } = defineProps<{
  href: string;
  /** Its words are only the address. */
  isBare?: boolean;
}>();

// Model output is not trusted. Other schemes could open apps or files.
const isSafe = computed(() => /^(https?:\/\/|mailto:)/i.test(href));
/** `main.ts:12` only looks as if it had a scheme. */
const isLocal = computed(
  () => !href.startsWith("#") && (/^[^:]+:\d+(?:[-:]\d+)?$/.test(href) || !/^[a-z][a-z\d+.-]*:|^\/\//i.test(href)),
);
const openLocal = inject(OPEN_LOCAL, null);
/** The name of the file, for its icon. A folder has none. */
const file = computed(() => /[^/]+\.\w+$/.exec(splitAddress(href).path)?.[0]);

const github = computed(() => (isSafe.value ? githubLink(href) : null));
const help = inject(GITHUB_HELP, null);
const link = useTemplateRef<HTMLElement>("link");
/** A short stay is enough, and a pointer that only passes shows nothing. */
const REST = 350;
const showsCard = shallowRef(false);
let timer: number | undefined;
function rest() {
  window.clearTimeout(timer);
  if (help && github.value) timer = window.setTimeout(() => (showsCard.value = true), REST);
}
function leave() {
  window.clearTimeout(timer);
  showsCard.value = false;
}
onBeforeUnmount(leave);

const isOpening = shallowRef(false);
async function open(event: MouseEvent) {
  leave();
  if (help && github.value && !hasMainModifier(event)) {
    if (isOpening.value) return;
    isOpening.value = true;
    const isShown = await help.open(github.value).finally(() => (isOpening.value = false));
    if (isShown) return;
  }
  openUrl(href).catch((error: unknown) => console.error("Could not open the link.", error));
}
</script>

<template>
  <a
    v-if="github"
    ref="link"
    :href="href"
    :title="help ? undefined : href"
    class="github"
    :class="{ opening: isOpening }"
    :aria-busy="isOpening"
    @click.prevent="open"
    @pointerenter="rest"
    @pointerleave="leave"
    @focus="rest"
    @blur="leave"
    ><Github class="icon" :size="14" aria-hidden="true" /><template v-if="isBare">{{ github.label }}</template
    ><slot v-else /><component
      :is="help.card"
      v-if="help && showsCard && link"
      :link="github"
      :anchor="link"
      @close="leave"
  /></a>
  <a v-else-if="isSafe" :href="href" :title="href" @click.prevent="open"><slot /></a>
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

.github {
  transition: opacity var(--duration-fast) var(--ease-out);
}

.opening {
  opacity: 0.55;
}
</style>
