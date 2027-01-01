<script setup lang="ts">
import { convertFileSrc } from "@tauri-apps/api/core";
import { openUrl } from "@tauri-apps/plugin-opener";
import { onBeforeUnmount, onMounted, shallowRef, useTemplateRef, watch } from "vue";
import { Code, WindowPointer } from "reicon-vue";
import { themeRevision } from "../../lib/theme";
import CopyButton from "../CopyButton.vue";
import IconButton from "../IconButton.vue";
import { isMotionOff } from "../motion";
import CodeBlock from "./CodeBlock.vue";
import PendingBlock from "./PendingBlock.vue";
import { colorsNow, wholePage } from "./sealed-page";

/**
 * A page that an agent made, such as a small tool. It is not trusted. It runs in a frame that reaches nothing
 * (`sealed_page.rs`), and can only tell its height and ask to open a link.
 */
const { code, title } = defineProps<{ code: string; title: string }>();

const TALLEST = 4000;
/** A page whose height follows the frame would grow for ever. */
const MOST_CHANGES = 60;
/** By then it would have told its height. */
const PATIENCE = 8000;

const root = useTemplateRef<HTMLElement>("root");
const frame = useTemplateRef<HTMLIFrameElement>("frame");
const showsCode = shallowRef(false);
/** Made when it comes into view, because a long chat can have many. */
const isNear = shallowRef(false);
const height = shallowRef(heights.get(code) ?? 0);
const isThere = shallowRef(false);
const problem = shallowRef("");
let changes = 0;
let timer: number | undefined;

const give = (message: object) => frame.value?.contentWindow?.postMessage(message, "*");

function hear({ source, data }: MessageEvent) {
  if (!source || source !== frame.value?.contentWindow || typeof data !== "object" || !data) return;
  if (data.kind === "ready") {
    changes = 0;
    give({ html: wholePage(code, isMotionOff()) });
  } else if (data.kind === "height" && Number.isFinite(data.height)) {
    window.clearTimeout(timer);
    isThere.value = true;
    if (++changes > MOST_CHANGES && !frame.value.matches(":focus, :hover")) return;
    height.value = Math.min(TALLEST, Math.max(24, data.height));
    remember(code, height.value);
  } else if (data.kind === "problem") {
    problem.value = `Its script stopped: ${String(data.message).slice(0, 200)}`;
  } else if (data.kind === "leave") {
    frame.value.blur();
    root.value?.focus({ preventScroll: true });
  } else if (data.kind === "link" && /^https?:\/\//i.test(data.address)) {
    // Only after a real click in it, so that no page opens something by itself.
    if (document.activeElement !== frame.value || navigator.userActivation?.isActive === false) return;
    openUrl(data.address).catch((reason) => (problem.value = `The link did not open. ${String(reason)}`));
  }
}

function start() {
  isNear.value = true;
  timer = window.setTimeout(() => {
    if (isThere.value) return;
    problem.value = "The page did not show.";
    showsCode.value = true;
  }, PATIENCE);
}
const watcher = new IntersectionObserver(
  ([entry]) => {
    if (!entry.isIntersecting) return;
    watcher.disconnect();
    start();
  },
  { rootMargin: "400px" },
);
onMounted(() => {
  window.addEventListener("message", hear);
  if (root.value) watcher.observe(root.value);
});
onBeforeUnmount(() => {
  window.removeEventListener("message", hear);
  window.clearTimeout(timer);
  watcher.disconnect();
});
watch(themeRevision, () => give({ colors: colorsNow() }));
</script>

<script lang="ts">
/** So that a page that comes back into view does not move what is below it. */
const heights = new Map<string, number>();

function remember(code: string, height: number): void {
  heights.delete(code);
  heights.set(code, height);
  if (heights.size > 100) heights.delete(heights.keys().next().value!);
}
</script>

<template>
  <figure ref="root" class="sealed" tabindex="-1">
    <figcaption v-if="!showsCode" class="head">
      <span class="title">{{ title }}</span>
      <IconButton small :icon="Code" label="Show the code" @click="showsCode = true" />
      <CopyButton :text="code" label="Copy code" />
    </figcaption>
    <!-- It stays while the code shows, so that what the user did in it is not lost. -->
    <div v-show="!showsCode" class="place" :style="{ height: height ? `${height}px` : undefined }">
      <PendingBlock v-if="!isThere && !height" :label="`Opening “${title}”…`" />
      <!-- Never `allow-same-origin`: then it could reach the app. -->
      <iframe
        v-if="isNear"
        ref="frame"
        class="frame"
        :class="{ there: isThere }"
        :src="convertFileSrc('', 'kraken-page')"
        :title="title"
        sandbox="allow-scripts allow-forms"
        allow=""
        referrerpolicy="no-referrer"
      />
    </div>
    <CodeBlock v-if="showsCode" :code="code" language="html" has-head :note="problem">
      <IconButton v-if="isThere" small :icon="WindowPointer" label="Show the page" @click="showsCode = false" />
    </CodeBlock>
    <p v-else-if="problem" class="problem" role="status">{{ problem }}</p>
  </figure>
</template>

<style scoped>
.sealed {
  margin: 0;
  outline: none;
}

.head {
  display: flex;
  align-items: center;
  min-height: 28px;
  user-select: none;
  -webkit-user-select: none;
}

.title {
  flex: 1;
  min-width: 0;
  font-size: var(--text-small);
  font-weight: 600;
}

.place {
  position: relative;
  min-height: 24px;
}

.frame {
  position: absolute;
  inset: 0;
  width: 100%;
  height: 100%;
  border: 0;
  /* Else the browser paints white behind a page of another color scheme. */
  color-scheme: dark;
  opacity: 0;
  transition: opacity var(--duration-fast) var(--ease-out);
}

.frame.there {
  opacity: 1;
}

.problem {
  margin: var(--space-1) 0 0;
  color: var(--text-tertiary);
  font-size: 12px;
}
</style>
