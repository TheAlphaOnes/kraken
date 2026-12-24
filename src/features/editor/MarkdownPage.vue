<script setup lang="ts">
import { computed, nextTick, onBeforeUnmount, onMounted, shallowRef, useTemplateRef, watch } from "vue";
import { filesOf } from "../project/api";
import { parentFolder } from "../project/project-store";
import MarkdownText from "../../ui/markdown/MarkdownText.vue";
import type { PageActions } from "../../ui/markdown/render";
import { useOpenFilesStore, type OpenFile } from "./open-files-store";

/** A Markdown file as its readers see it. */
const { file } = defineProps<{ file: OpenFile }>();
const openFiles = useOpenFilesStore();
const page = useTemplateRef<HTMLElement>("page");

const source = computed(() => file.doc.toString());

/** The path in the project that an address in this file means. Null outside the project. */
function resolve(address: string): string | null {
  const [path] = address.split(/[?#]/);
  let decoded = path;
  try {
    decoded = decodeURIComponent(path);
  } catch {
    // A name with a percent sign that is not a code.
  }
  const parts = decoded.startsWith("/") ? [] : parentFolder(file.path).split("/").filter(Boolean);
  for (const part of decoded.split("/")) {
    if (part === ".." && parts.pop() === undefined) return null;
    if (part && part !== "." && part !== "..") parts.push(part);
  }
  return parts.join("/");
}

const actions: PageActions = {
  open(address) {
    if (address.startsWith("#")) {
      const id = decodeURIComponent(address.slice(1)).toLowerCase();
      page.value?.querySelector(`[data-heading="${CSS.escape(id)}"]`)?.scrollIntoView({ block: "start" });
      return;
    }
    const path = resolve(address);
    if (path) void openFiles.open(path);
  },
  check: (line) => openFiles.toggleTask(file.path, line),
  picture: async (address) => {
    const path = resolve(address);
    if (!path) throw new Error("This picture is not in the project.");
    return filesOf(file.project).picture(path);
  },
};

/** Where the reader was, for each file while the app runs. */
const places = shallowRef(new Map<string, number>());
const keep = (path: string) => page.value && places.value.set(path, page.value.scrollTop);
async function show() {
  await nextTick();
  if (page.value) page.value.scrollTop = places.value.get(file.path) ?? 0;
}
watch(
  () => file.path,
  (_, previous) => {
    keep(previous);
    void show();
  },
);
onMounted(() => page.value?.focus({ preventScroll: true }));
onBeforeUnmount(() => keep(file.path));
</script>

<template>
  <!-- Takes the focus, so that the arrows scroll it. -->
  <article ref="page" class="page" tabindex="0" :aria-label="file.path">
    <MarkdownText class="text" :source="source" :page="actions" />
  </article>
</template>

<style scoped>
.page {
  min-height: 0;
  padding: var(--space-6) var(--space-6) calc(var(--bottom-bar-clearance) + var(--editor-tabs-height) + var(--space-6));
  outline: none;
  overflow-y: auto;
  user-select: text;
  -webkit-user-select: text;
  cursor: text;
}

.text {
  max-width: 760px;
  margin-inline: auto;
}
</style>
