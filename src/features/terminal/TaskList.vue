<script setup lang="ts">
import AgentLogo from "../chat/AgentLogo.vue";

export interface TaskItem {
  key: string;
  title: string;
  detail: string;
  agent: string;
}

const { items, activeKey } = defineProps<{
  items: TaskItem[];
  activeKey: string | null;
}>();

const emit = defineEmits<{ select: [key: string] }>();
</script>

<template>
  <section class="tasks" aria-label="Background tasks">
    <header class="header">
      <h2 class="title">Background tasks</h2>
    </header>
    <ul class="list">
      <li v-for="item in items" :key="item.key" class="item" :class="{ active: item.key === activeKey }">
        <button
          type="button"
          class="open"
          :aria-current="item.key === activeKey ? 'true' : undefined"
          @click="emit('select', item.key)"
        >
          <AgentLogo :agent="item.agent" :size="14" />
          <span class="name">{{ item.title }}</span>
          <span class="detail">{{ item.detail }}</span>
        </button>
      </li>
    </ul>
  </section>
</template>

<style scoped>
.tasks {
  display: flex;
  flex: none;
  flex-direction: column;
  gap: var(--space-1);
  max-height: 40%;
  min-height: 0;
  padding: 0 var(--space-2) var(--space-2);
  border-top: 1px solid var(--border-default);
}

.header {
  display: flex;
  flex: none;
  align-items: center;
  height: var(--header-height);
  padding: 0 0 0 var(--space-2);
}

.title {
  margin: 0;
  font-size: var(--text-small);
  font-weight: 600;
}

.list {
  display: grid;
  flex: 1;
  gap: 1px;
  min-height: 0;
  margin: 0;
  padding: 0;
  overflow-y: auto;
  list-style: none;
}

.item {
  display: flex;
  align-items: center;
  height: 28px;
  border-radius: var(--radius-small);
  color: var(--text-secondary);
  font-size: var(--text-small);
  transition:
    color var(--duration-fast) var(--ease-out),
    background-color var(--duration-fast) var(--ease-out);
}

.item:hover {
  background: var(--bg-hover);
}

.item.active {
  background: var(--bg-selected);
  color: var(--text-primary);
}

.open {
  display: flex;
  flex: 1;
  align-items: center;
  gap: var(--space-2);
  min-width: 0;
  height: 100%;
  padding: 0 var(--space-2);
  border: 0;
  border-radius: var(--radius-small);
  background: none;
  font: inherit;
  text-align: left;
}

.name {
  flex: 1;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.detail {
  flex: none;
  color: var(--accent-text);
  font-size: 12px;
}
</style>
