<script setup lang="ts">
import { h, shallowRef, watch, type VNodeChild } from "vue";

const { tex, isDisplay } = defineProps<{ tex: string; isDisplay: boolean }>();

const formula = shallowRef<VNodeChild>(null);

/** What a formula needs. Links, pictures and scripts are not among it. */
const TAGS = new Set(
  "math menclose mfrac mi mn mo mover mpadded mphantom mroot mrow mspace msqrt mstyle msub msubsup msup mtable mtd mtext mtr munder munderover".split(
    " ",
  ),
);
const ATTRIBUTES = new Set(
  "display accent accentunder columnalign columnlines columnspacing displaystyle fence height largeop linethickness lspace mathbackground mathcolor mathsize mathvariant maxsize minsize notation rowlines rowspacing rspace scriptlevel separator stretchy voffset width".split(
    " ",
  ),
);

/** The formula as nodes of our own, so that no markup is injected. */
function toNode(node: Node): VNodeChild {
  if (node.nodeType === Node.TEXT_NODE) return node.textContent;
  // The annotation repeats the source.
  if (!(node instanceof Element) || node.localName === "annotation") return null;
  const children = [...node.childNodes].map(toNode);
  if (!TAGS.has(node.localName)) return children;
  const attributes = [...node.attributes].filter(({ name }) => ATTRIBUTES.has(name));
  return h(node.localName, Object.fromEntries(attributes.map(({ name, value }) => [`^${name}`, value])), children);
}

watch(
  () => [tex, isDisplay] as const,
  async () => {
    const wanted = tex;
    try {
      // Loaded with the first formula.
      const { default: katex } = await import("katex");
      if (tex !== wanted) return;
      const markup = katex.renderToString(tex, {
        displayMode: isDisplay,
        output: "mathml", // The system has the letters, so it needs no fonts and no styles.
        trust: false,
        strict: "ignore",
        maxSize: 20,
        maxExpand: 1000,
      });
      const math = new DOMParser().parseFromString(markup, "text/html").querySelector("math");
      formula.value = math && toNode(math);
    } catch (error) {
      // The source of a formula is still readable.
      formula.value = null;
      console.error("Could not show the formula.", error);
    }
  },
  { immediate: true },
);
</script>

<template>
  <span class="math" :class="{ display: isDisplay }" :title="tex">
    <component :is="() => formula" v-if="formula" />
    <code v-else>{{ tex }}</code>
  </span>
</template>

<style scoped>
.math {
  font-size: 1.08em;
}

.display {
  display: block;
  padding-block: var(--space-1);
  overflow-x: auto;
  text-align: center;
}
</style>
