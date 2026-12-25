<script setup lang="ts">
import { shallowRef, watch } from "vue";
import { Code, Image } from "reicon-vue";
import { themeRevision } from "../../lib/theme";
import CopyButton from "../CopyButton.vue";
import IconButton from "../IconButton.vue";
import ImageViewer from "../ImageViewer.vue";
import CodeBlock from "./CodeBlock.vue";

/** A Mermaid diagram. What cannot be drawn is shown as code. */
const { code } = defineProps<{ code: string }>();

const picture = shallowRef<string | null>(null);
const problem = shallowRef("");
const showsCode = shallowRef(false);
const isLarge = shallowRef(false);

/** The colors of the drawing. A picture inherits none, so it gets their values. */
const COLORS = {
  bg: "--bg-root",
  fg: "--text-primary",
  muted: "--text-secondary",
  line: "--text-tertiary",
  surface: "--bg-raised",
  "surface-alt": "--bg-panel",
  border: "--border-strong",
  accent: "--accent-text",
  critical: "--text-danger",
};

async function draw() {
  const wanted = code;
  try {
    // Loaded with the first diagram, and each kind of diagram when it is used.
    const { renderAsync } = await import("pele/lazy");
    const { svg } = await renderAsync(code, {
      links: false,
      images: false,
      autoDirection: false,
      fontFamily: "-apple-system, BlinkMacSystemFont, system-ui, sans-serif",
    });
    if (code !== wanted) return;
    const styles = getComputedStyle(document.documentElement);
    const drawing = new DOMParser().parseFromString(svg, "image/svg+xml").documentElement as unknown as SVGSVGElement;
    for (const [name, token] of Object.entries(COLORS)) {
      drawing.style.setProperty(`--pele-${name}`, styles.getPropertyValue(token).trim());
    }
    // In a picture nothing can run, load or reach the page.
    picture.value = `data:image/svg+xml,${encodeURIComponent(new XMLSerializer().serializeToString(drawing))}`;
    problem.value = "";
  } catch (error) {
    if (code !== wanted) return;
    picture.value = null;
    problem.value = error instanceof Error ? error.message.split("\n")[0].replace(/:$/, "") : String(error);
  }
}
watch([() => code, themeRevision], draw, { immediate: true });
</script>

<template>
  <figure v-if="picture && !showsCode" class="diagram">
    <figcaption class="head">
      <span class="name">Diagram</span>
      <IconButton small :icon="Code" label="Show the code" @click="showsCode = true" />
      <CopyButton :text="code" label="Copy code" />
    </figcaption>
    <button type="button" class="open" aria-label="Show the diagram large" @click="isLarge = true">
      <img class="picture" :src="picture" alt="" draggable="false" />
    </button>
    <ImageViewer v-if="isLarge" :source="picture" name="Diagram" @close="isLarge = false" />
  </figure>
  <CodeBlock v-else :code="code" language="mermaid" has-head :note="problem && `Not drawn: ${problem}`">
    <IconButton v-if="picture" small :icon="Image" label="Show the diagram" @click="showsCode = false" />
  </CodeBlock>
</template>

<style scoped>
.diagram {
  margin: 0;
  border-radius: var(--radius-medium);
  background: var(--bg-root);
}

.head {
  display: flex;
  align-items: center;
  padding: 4px 4px 0 var(--space-3);
  user-select: none;
  -webkit-user-select: none;
}

.name {
  flex: 1;
  color: var(--text-tertiary);
  font-size: 12px;
}

.open {
  display: grid;
  justify-items: center;
  width: 100%;
  padding: var(--space-2) var(--space-4) var(--space-4);
  border: 0;
  border-radius: var(--radius-medium);
  background: none;
  cursor: zoom-in;
}

.picture {
  max-width: 100%;
  max-height: 480px;
}
</style>
