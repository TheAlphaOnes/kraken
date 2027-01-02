<script setup lang="ts">
import { computed, inject, onScopeDispose, shallowRef, watch } from "vue";
import type { ThemedToken } from "shiki";
import { Play, TextalignJustifyleft } from "reicon-vue";
import CopyButton from "../CopyButton.vue";
import IconButton from "../IconButton.vue";
import FileIcon from "../file-icons/FileIcon.vue";
import { createGrowingHighlight, highlight, highlighted } from "../../lib/highlight";
import { commandOf, RUN_COMMAND } from "./run-command";

const { code, language, file, hasHead, isOpen, note } = defineProps<{
  code: string;
  language?: string;
  /** The file that the code is from. */
  file?: string;
  /** The language and the buttons stand above the code. Otherwise they show over it, under the pointer. */
  hasHead?: boolean;
  /** An agent still writes it. */
  isOpen?: boolean;
  /** Stands below the code. */
  note?: string;
}>();

const run = inject(RUN_COMMAND, null);
const command = computed(() => (run && hasHead && !isOpen ? commandOf(code, language) : null));

/** Code that was colored before shows its colors at once, for example when its chat opens again. */
const known = language ? highlighted(code, language.toLowerCase()) : undefined;
const lines = shallowRef<ThemedToken[][] | null>(known ?? null);
/** The code that `lines` belongs to. Newer text shows plain until it is colored. */
const coloredCode = shallowRef(known ? code : "");

const highlightGrowing = createGrowingHighlight();
/** Code that an agent still writes is colored only this often. */
const COLOR_DELAY = 250;
let timer: number | undefined;
let lastTime = -Infinity;

async function color() {
  timer = undefined;
  lastTime = performance.now();
  const [nextCode, nextLanguage] = [code, language];
  if (!nextLanguage || (lines.value && coloredCode.value === nextCode)) return;
  try {
    const name = nextLanguage.toLowerCase();
    const colored = await (isOpen ? highlightGrowing(nextCode, name) : highlight(nextCode, name, true));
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
  <figure class="block" :class="{ headed: hasHead }">
    <figcaption class="tools">
      <span v-if="file" class="language file" :title="file"><FileIcon :name="file" />{{ file }}</span>
      <span v-else-if="language || hasHead" class="language">{{ language ?? "Text" }}</span>
      <slot />
      <IconButton v-if="command" small :icon="Play" label="Write in a new terminal" @click="run?.(command)" />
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
    ><code v-if="lines && code.startsWith(coloredCode)"><span
      v-for="(line, i) in lines" :key="i" v-memo="[line, i < lines.length - 1]"
    ><span
      v-for="(token, j) in line" :key="j" :style="{ color: token.color }"
    >{{ token.content }}</span>{{ i < lines.length - 1 ? "\n" : "" }}</span>{{ code.slice(coloredCode.length) }}</code><code v-else>{{ code }}</code></pre>
    <p v-if="note" class="note">{{ note }}</p>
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

.headed > .tools {
  position: static;
  padding: 4px 4px 0 var(--space-3);
  opacity: 1;
}

.headed > .tools > .language {
  flex: 1;
  padding: 0;
}

.headed > .code {
  padding-top: var(--space-1);
}

.file {
  display: flex;
  align-items: center;
  gap: 6px;
  min-width: 0;
  overflow: hidden;
  color: var(--text-secondary);
  text-overflow: ellipsis;
  white-space: nowrap;
}

.note {
  margin: 0;
  padding: 0 var(--space-3) var(--space-2);
  color: var(--text-tertiary);
  font-size: 12px;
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
