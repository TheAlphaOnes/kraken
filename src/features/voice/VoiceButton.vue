<script setup lang="ts">
import { Microphone } from "reicon-vue";
import { shortcutLabel } from "../../lib/platform";
import IconButton from "../../ui/IconButton.vue";
import { useVoiceStore } from "./voice-store";

/** Speak instead of typing: a click starts, and holding it records until it is let go. */
const { id } = defineProps<{ id: string }>();
const emit = defineEmits<{ used: [] }>();

const voice = useVoiceStore();
/** A shorter press is a click. */
const HOLD = 400;

function start() {
  void voice.start(id);
  emit("used");
}

function press(event: PointerEvent) {
  if (event.button !== 0) return;
  // The cursor stays in the message.
  event.preventDefault();
  const since = event.timeStamp;
  start();
  // The button is gone by then, because the bar takes its place.
  const letGo = (end: PointerEvent) => {
    window.removeEventListener("pointerup", letGo);
    window.removeEventListener("pointercancel", letGo);
    if (end.timeStamp - since > HOLD && voice.recording === id) voice.stop();
  };
  window.addEventListener("pointerup", letGo);
  window.addEventListener("pointercancel", letGo);
}
</script>

<template>
  <!-- A click without a pointer is the keyboard. -->
  <IconButton
    :icon="Microphone"
    label="Speak, or hold to speak"
    :shortcut="shortcutLabel('D', { shift: true })"
    @pointerdown="press"
    @click="$event.detail === 0 && start()"
  />
</template>
