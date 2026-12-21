<script setup lang="ts">
import { shallowRef, watch } from "vue";
import type { ThemedToken } from "shiki";
import CopyButton from "../CopyButton.vue";
import { highlight } from "../../../lib/highlight";

const { code, language } = defineProps<{ code: string; language?: string }>();

const lines = shallowRef<ThemedToken[][] | null>(null);
/** The code that `lines` belongs to. Newer text shows plain until it is colored. */
const coloredCode = shallowRef("");

watch(
  () => [code, language] as const,
  async ([nextCode, nextLanguage], _, onCleanup) => {
    if (!nextLanguage) return;
    let isStale = false;
    onCleanup(() => {
      isStale = true;
    });
    try {
      const colored = await highlight(nextCode, nextLanguage.toLowerCase());
      if (isStale) return;
      lines.value = colored;
      coloredCode.value = nextCode;
    } catch (error) {
      // Plain code is still readable.
      console.error("Could not highlight the code.", error);
    }
  },
  { immediate: true },
);
</script>

<template>
  <figure class="block">
    <CopyButton class="copy" :text="code" label="Copy code" />
    <pre class="code" tabindex="0"><code v-if="lines && code.startsWith(coloredCode)"><template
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
  border: 1px solid var(--border-default);
  border-radius: var(--radius-medium);
  background: var(--bg-root);
  overflow: hidden;
}

.copy {
  position: absolute;
  top: 6px;
  right: 6px;
  background: var(--bg-root); /* Long lines pass below it. */
  opacity: 0;
  transition: opacity var(--duration-fast) var(--ease-out);
}

.block:is(:hover, :focus-within) > .copy {
  opacity: 1;
}

.code {
  margin: 0;
  padding: var(--space-2) var(--space-3);
  overflow-x: auto;
  font: var(--text-small) / 1.6 var(--font-mono);
  tab-size: 2;
}
</style>
