<script setup lang="ts">
import { AlertTriangle, Danger, InfoCircle, Lightbulb, Star } from "reicon-vue";
import type { AlertKind } from "./render";

defineProps<{ kind: AlertKind }>();

const KINDS = {
  note: { name: "Note", icon: InfoCircle, color: "var(--text-running)" },
  tip: { name: "Tip", icon: Lightbulb, color: "var(--text-success)" },
  important: { name: "Important", icon: Star, color: "var(--code-token-keyword)" },
  warning: { name: "Warning", icon: AlertTriangle, color: "var(--text-warning)" },
  caution: { name: "Caution", icon: Danger, color: "var(--text-danger)" },
};
</script>

<template>
  <div class="alert" role="note" :style="{ '--kind': KINDS[kind].color }">
    <span class="name"><component :is="KINDS[kind].icon" :size="14" aria-hidden="true" />{{ KINDS[kind].name }}</span>
    <slot />
  </div>
</template>

<style scoped>
.alert {
  display: grid;
  gap: var(--space-1);
  padding-left: var(--space-3);
  border-left: 2px solid var(--kind);
}

.name {
  display: flex;
  align-items: center;
  gap: 6px;
  color: var(--kind);
  font-size: var(--text-small);
  font-weight: 600;
}
</style>
