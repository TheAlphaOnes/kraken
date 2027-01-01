<script setup lang="ts">
import { computed } from "vue";
import { Maximize } from "reicon-vue";
import { useBrowserScreen } from "./agent-screen";
import { agentPageId, titleOf, useWebStore } from "./web-store";

/** What the browser of the chat shows now, small. A click opens it beside the chat. */
const { chat, port } = defineProps<{ chat: string; port: number }>();
const emit = defineEmits<{ open: []; gone: [] }>();

const store = useWebStore();
const page = computed(() => store.pageOf(agentPageId(chat)));

const { picture, drawn } = useBrowserScreen(
  () => port,
  4,
  () => emit("gone"),
  (url, title) => store.tellAgent(agentPageId(chat), url, title),
);
</script>

<template>
  <section class="browser" aria-label="Browser">
    <header class="header" data-tauri-drag-region><h2 class="title">Browser</h2></header>
    <button type="button" class="screen" :title="page?.url || undefined" @click="emit('open')">
      <span class="picture">
        <img v-if="picture" :src="picture" alt="" draggable="false" @load="drawn" @error="drawn" />
      </span>
      <span class="name">
        <span class="text">{{ page ? titleOf(page) : "Agent’s browser" }}</span>
        <Maximize class="icon" :size="14" aria-label="Open" />
      </span>
    </button>
  </section>
</template>

<style scoped>
.browser {
  flex: none;
}

.header {
  display: flex;
  align-items: center;
  height: var(--header-height);
  padding-inline: var(--space-4);
}

.title {
  margin: 0;
  font-size: var(--text-small);
  font-weight: 600;
  pointer-events: none; /* Lets the header behind it drag the window. */
}

.screen {
  display: block;
  width: calc(100% - var(--space-2) * 2);
  margin-inline: var(--space-2);
  padding: var(--space-2);
  border: 0;
  border-radius: var(--radius-large);
  background: none;
  color: var(--text-secondary);
  font: inherit;
  font-size: var(--text-small);
  text-align: left;
  transition: background-color var(--duration-fast) var(--ease-out);
}

.screen:hover {
  background: var(--bg-hover);
  color: var(--text-primary);
}

.picture {
  display: block;
  aspect-ratio: 16 / 9;
  border-radius: var(--radius-medium);
  background: var(--bg-raised);
  overflow: hidden;
}

.picture img {
  display: block;
  width: 100%;
  height: 100%;
  object-fit: cover;
  object-position: top left;
}

.name {
  display: flex;
  align-items: center;
  gap: var(--space-2);
  margin-top: var(--space-2);
}

.text {
  flex: 1;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.icon {
  flex: none;
  color: var(--text-tertiary);
}
</style>
