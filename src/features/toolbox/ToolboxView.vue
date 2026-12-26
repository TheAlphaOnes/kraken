<script setup lang="ts">
import { shallowRef, watch } from "vue";
import ChoiceGroup from "../../ui/ChoiceGroup.vue";
import InstructionsTab from "./instructions/InstructionsTab.vue";
import ServersTab from "./servers/ServersTab.vue";
import SkillsTab from "./skills/SkillsTab.vue";

const emit = defineEmits<{ open: [path: string] }>();

/** What the user gives to every agent. The tabs share nothing, also not a search. */
const TABS = [
  { value: "skills", label: "Skills" },
  { value: "instructions", label: "Instructions" },
  { value: "servers", label: "Servers" },
] as const;
type Tab = (typeof TABS)[number]["value"];

const TAB_KEY = "kraken.toolbox-tab";
const tab = shallowRef<Tab>(TABS.find(({ value }) => value === localStorage.getItem(TAB_KEY))?.value ?? "skills");
watch(tab, (tab) => localStorage.setItem(TAB_KEY, tab));
</script>

<template>
  <div class="toolbox">
    <header class="header">
      <h1 class="heading">Toolbox</h1>
      <ChoiceGroup v-model="tab" :options="TABS" label="What to show" />
    </header>
    <SkillsTab v-if="tab === 'skills'" class="tab" @open="emit('open', $event)" />
    <InstructionsTab v-else-if="tab === 'instructions'" class="tab" />
    <ServersTab v-else class="tab" />
  </div>
</template>

<style scoped>
.toolbox {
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
  max-width: calc(var(--composer-width) + 2 * var(--space-3));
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
  width: 100%;
  min-height: 0;
}
</style>
