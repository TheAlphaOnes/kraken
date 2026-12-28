<script setup lang="ts">
import { computed, onBeforeUnmount, shallowRef, watch } from "vue";
import { Check, Microphone, X } from "reicon-vue";
import { shortcutLabel } from "../../lib/platform";
import IconButton from "../../ui/IconButton.vue";
import { useVoiceStore } from "./voice-store";

/** Speak instead of typing. While it records, it shows that it hears the user. */
const { id } = defineProps<{ id: string }>();
const emit = defineEmits<{ used: [] }>();

const voice = useVoiceStore();
const dictation = computed(() => voice.dictationOf(id));
const isOn = computed(() => dictation.value?.isRecording || dictation.value?.isStarting);
const SHORTCUT = shortcutLabel("D", { shift: true });

const BARS = 5;
/** The last moments, the newest at the right. */
const levels = shallowRef<number[]>(Array(BARS).fill(0));
watch(
  () => dictation.value,
  (now) => (levels.value = now?.isRecording ? [...levels.value.slice(1), now.level] : Array(BARS).fill(0)),
);

const now = shallowRef(Date.now());
const timer = window.setInterval(() => isOn.value && (now.value = Date.now()), 500);
onBeforeUnmount(() => window.clearInterval(timer));
const time = computed(() => {
  const { startedAt = 0 } = dictation.value ?? {};
  const seconds = startedAt ? Math.max(0, Math.floor((now.value - startedAt) / 1000)) : 0;
  return `${Math.floor(seconds / 60)}:${String(seconds % 60).padStart(2, "0")}`;
});

function toggle() {
  if (isOn.value) voice.stop();
  else void voice.start(id);
  emit("used");
}

function cancel() {
  voice.cancel(id);
  emit("used");
}
</script>

<template>
  <div v-if="isOn" class="recording">
    <IconButton small :icon="X" label="Discard" shortcut="Esc" @click="cancel" />
    <span class="bars" data-progress aria-hidden="true">
      <span v-for="(level, i) in levels" :key="i" class="bar" :style="{ '--level': level }" />
    </span>
    <span class="time">{{ dictation?.isStarting ? "Opening…" : time }}</span>
    <IconButton small :icon="Check" label="Write it" :shortcut="SHORTCUT" @click="toggle" />
  </div>
  <span v-else-if="dictation?.isWriting" class="writing" role="status" data-progress>Writing…</span>
  <IconButton v-else :icon="Microphone" label="Speak" :shortcut="SHORTCUT" @click="toggle" />
</template>

<style scoped>
.recording {
  display: flex;
  flex: none;
  align-items: center;
  gap: var(--space-1);
  height: var(--control-size);
  padding-inline: var(--space-1);
  border-radius: calc(var(--control-size) / 2);
  background: var(--bg-selected);
  font-size: var(--text-small);
}

.bars {
  display: flex;
  align-items: center;
  gap: 2px;
  height: 16px;
}

.bar {
  width: 2px;
  height: 16px;
  border-radius: 1px;
  background: var(--accent-text);
  transform: scaleY(max(0.15, var(--level)));
  transition: transform 100ms linear;
}

.time {
  min-width: 30px;
  color: var(--text-secondary);
  font-variant-numeric: tabular-nums;
  text-align: center;
}

.writing {
  flex: none;
  padding-inline: var(--space-2);
  color: var(--text-secondary);
  font-size: var(--text-small);
  animation: breathe 1.4s ease-in-out infinite alternate;
}

@keyframes breathe {
  to {
    opacity: 0.45;
  }
}
</style>
