<script setup lang="ts" generic="T extends string">
import { computed, h, shallowRef, useTemplateRef } from "vue";
import { Check, ChevronDown, type IconComponent } from "reicon-vue";
import Button from "./Button.vue";
import ContextMenu from "./ContextMenu.vue";

/** One of several, in a menu. For more or longer choices than `ChoiceGroup` has room for. */
const { options, label } = defineProps<{
  options: readonly { value: T; label: string; startsGroup?: boolean }[];
  label: string;
}>();
const chosen = defineModel<T>({ required: true });

/** The room of the check, so that all names stand in one line. */
const Unchecked = (() => h("svg", { width: 15, height: 15 })) as unknown as IconComponent;

const root = useTemplateRef<HTMLElement>("root");
const menu = shallowRef<{ x: number; y: number } | null>(null);
const shown = computed(() => options.find(({ value }) => value === chosen.value)?.label ?? options[0].label);
const items = computed(() =>
  options.map(({ value, label, startsGroup }) => ({
    label,
    startsGroup,
    icon: value === chosen.value ? Check : Unchecked,
    run: () => {
      chosen.value = value;
      focus();
    },
  })),
);
const focus = () => root.value?.querySelector("button")?.focus();

function open() {
  const { left, bottom } = root.value!.getBoundingClientRect();
  menu.value = { x: left, y: bottom + 4 };
}
function close(isCancelled: boolean) {
  menu.value = null;
  if (isCancelled) focus();
}
</script>

<template>
  <span ref="root" class="picker">
    <Button aria-haspopup="menu" :aria-label="`${label}: ${shown}`" @click="open">
      {{ shown }}
      <ChevronDown :size="12" aria-hidden="true" />
    </Button>
    <ContextMenu v-if="menu" v-bind="menu" :items="items" :label="label" @close="close" />
  </span>
</template>

<style scoped>
.picker {
  flex: none;
}
</style>
