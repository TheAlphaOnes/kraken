<script setup lang="ts">
import { shallowRef, watch } from "vue";
import ChoiceGroup from "../../ui/ChoiceGroup.vue";
import PerformanceTab from "./PerformanceTab.vue";
import TokensTab from "./TokensTab.vue";

const emit = defineEmits<{ chat: [id: string] }>();

const TABS = [
  { value: "tokens", label: "Tokens" },
  { value: "performance", label: "Performance" },
] as const;
type Tab = (typeof TABS)[number]["value"];

const TAB_KEY = "kraken.usage-tab";
const tab = shallowRef<Tab>(TABS.find(({ value }) => value === localStorage.getItem(TAB_KEY))?.value ?? "tokens");
watch(tab, (tab) => localStorage.setItem(TAB_KEY, tab));
</script>

<template>
  <div class="usage">
    <header class="header">
      <h1 class="heading">Usage</h1>
      <ChoiceGroup v-model="tab" :options="TABS" label="What to show" />
    </header>
    <TokensTab v-if="tab === 'tokens'" class="tab" />
    <PerformanceTab v-else class="tab" @chat="emit('chat', $event)" />
  </div>
</template>

<style scoped>
.usage {
  display: flex;
  flex-direction: column;
  height: 100%;
}

.header {
  display: flex;
  flex: none;
  align-items: center;
  justify-content: space-between;
  width: 100%;
  max-width: 720px;
  margin-inline: auto;
  padding: var(--space-6) var(--space-6) 0;
}

.heading {
  margin: 0;
  font-size: 20px;
  font-weight: 600;
  letter-spacing: -0.02em;
}

.tab {
  flex: 1;
  min-height: 0;
}
</style>
