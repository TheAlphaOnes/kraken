<script setup lang="ts">
import { onScopeDispose, shallowRef, watch } from "vue";
import type { ThemedToken } from "shiki";
import { TextalignJustifyleft } from "reicon-vue";
import CopyButton from "../CopyButton.vue";
import IconButton from "../IconButton.vue";
import { highlight } from "../../lib/highlight";

const { code, language } = defineProps<{ code: string; language?: string }>();

const lines = shallowRef<ThemedToken[][] | null>(null);
/** The code that `lines` belongs to. Newer text shows plain until it is colored. */
const coloredCode = shallowRef("");

/** Each time colors all of the code, so code that an agent still writes is colored only this often. */
const COLOR_DELAY = 250;
let timer: number | undefined;
let lastTime = -Infinity;

async function color() {
  timer = undefined;
  lastTime = performance.now();
  const [nextCode, nextLanguage] = [code, language];
  if (!nextLanguage) return;
  try {
    const colored = await highlight(nextCode, nextLanguage.toLowerCase());
    if (language !== nextLanguage || !code.startsWith(nextCode)) return;
    lines.value = colored;
    coloredCode.value = nextCode;
  } catch (error) {
    // Plain code is still readable.
    console.error("Could not highlight the code.", error);
  }
}

watch(
  () => [code, language],
  () => {
    if (timer !== undefined) return;
    const wait = lastTime + COLOR_DELAY - performance.now();
    if (wait <= 0) void color();
    else timer = window.setTimeout(color, wait);
  },
  { immediate: true },
);
onScopeDispose(() => window.clearTimeout(timer));

const isWrapped = shallowRef(false);
</script>

<template>
  <figure class="block">
    <figcaption class="tools">
      <span v-if="language" class="language">{{ language }}</span>
      <IconButton
        small
        :icon="TextalignJustifyleft"
        label="Wrap long lines"
        :aria-pressed="isWrapped"
        @click="isWrapped = !isWrapped"
      />
      <CopyButton :text="code" label="Copy code" />
    </figcaption>
    <pre
      class="code"
      :class="{ wrapped: isWrapped }"
      tabindex="0"
    ><code v-if="lines && code.startsWith(coloredCode)"><template
      v-for="(line, i) in lines" :key="i"
    ><span
      v-for="(token, j) in line" :key="j" :style="{ color: token.color }"
    >{{ token.content }}</span>{{ i < lines.length - 1 ? "\n" : "" }}</template>{{ code.slice(coloredCode.length) }}</code><code v-else>{{ code }}</code></pre>
  </figure>
</template>

<style scoped>
.block {
  position: relative;
  margin: 0;
  border-radius: var(--radius-medium);
  background: var(--bg-root);
  overflow: hidden;
}

.tools {
  position: absolute;
  top: 4px;
  right: 4px;
  display: flex;
  align-items: center;
  border-radius: var(--radius-small);
  user-select: none;
  -webkit-user-select: none;
  background: var(--bg-root); /* Long lines pass below it. */
  opacity: 0;
  transition: opacity var(--duration-fast) var(--ease-out);
}

.block:is(:hover, :focus-within) > .tools {
  opacity: 1;
}

.code {
  margin: 0;
  padding: var(--space-2) var(--space-3);
  overflow-x: auto;
  font: var(--text-small) / 1.6 var(--font-mono);
  tab-size: 2;
}

.wrapped {
  white-space: pre-wrap;
  overflow-wrap: anywhere;
}

.language {
  padding-inline: var(--space-2);
  color: var(--text-tertiary);
  font-size: 12px;
}
</style>
