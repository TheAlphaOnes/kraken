<script setup lang="ts">
import { onMounted, useTemplateRef } from "vue";
import { ArrowLeft } from "reicon-vue";
import IconButton from "../../ui/IconButton.vue";
import AddMachine from "./AddMachine.vue";
import MachineDetails from "./MachineDetails.vue";
import type { MachinePage } from "./machines-store";

/** Stands in the place of the settings: to add a machine, or one of them. */
const { page } = defineProps<{ page: NonNullable<MachinePage> }>();
const emit = defineEmits<{ close: []; open: [name: string] }>();

const back = useTemplateRef("back");
onMounted(() => (back.value?.$el as HTMLElement | undefined)?.focus({ preventScroll: true }));
</script>

<template>
  <section class="scroll" data-glide="center" aria-labelledby="machine-title" @keydown.esc="emit('close')">
    <div class="page">
      <header class="header">
        <IconButton ref="back" class="back" :icon="ArrowLeft" label="Back" @click="emit('close')" />
        <h1 id="machine-title" class="heading">{{ page.type === "add" ? "Add a machine" : page.name }}</h1>
      </header>
      <AddMachine v-if="page.type === 'add'" @added="emit('open', $event)" />
      <MachineDetails
        v-else
        :key="page.name"
        :name="page.name"
        @renamed="emit('open', $event)"
        @removed="emit('close')"
      />
    </div>
  </section>
</template>

<style scoped>
.scroll {
  height: 100%;
  overflow-y: auto;
}

.page {
  max-width: 720px;
  margin-inline: auto;
  padding: var(--space-6) var(--space-6) calc(var(--bottom-bar-clearance) + var(--space-4));
  font-size: var(--text-small);
}

.header {
  display: flex;
  align-items: center;
  gap: var(--space-2);
  min-height: var(--control-size);
  padding-bottom: var(--space-6);
}

/* Puts the arrow, not its hover background, on the line of the page. */
.back {
  margin-left: -7px;
}

.heading {
  flex: 1;
  min-width: 0;
  margin: 0;
  overflow: hidden;
  font-size: 20px;
  font-weight: 600;
  letter-spacing: -0.02em;
  text-overflow: ellipsis;
  white-space: nowrap;
}
</style>
