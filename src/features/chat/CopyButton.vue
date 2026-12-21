<script setup lang="ts">
import { onScopeDispose, shallowRef } from "vue";
import { Check, Copy } from "reicon-vue";
import IconButton from "../../ui/IconButton.vue";

const { text, label } = defineProps<{ text: string; label: string }>();

const CONFIRMATION_TIME = 1600;

const state = shallowRef<"idle" | "copied" | "failed">("idle");
let timer: number | undefined;

async function copy() {
  window.clearTimeout(timer);
  try {
    await navigator.clipboard.writeText(text);
    state.value = "copied";
  } catch {
    state.value = "failed";
  }
  timer = window.setTimeout(() => (state.value = "idle"), CONFIRMATION_TIME);
}

onScopeDispose(() => window.clearTimeout(timer));
</script>

<template>
  <IconButton
    small
    :icon="state === 'copied' ? Check : Copy"
    :label="state === 'copied' ? 'Copied' : state === 'failed' ? 'Could not copy. Try again' : label"
    @click="copy"
  />
</template>
