<script setup lang="ts">
import { computed, onBeforeUnmount, shallowRef } from "vue";
import { Check, X } from "reicon-vue";
import { shortcutLabel } from "../../lib/platform";
import { useSettingsStore } from "../../lib/settings";
import IconButton from "../../ui/IconButton.vue";
import { useVoiceStore, type Dictation } from "./voice-store";
import VoiceWave from "./VoiceWave.vue";

/** In place of the controls of the message box, from the first word until the last one is written. */
const { id, dictation } = defineProps<{ id: string; dictation: Dictation }>();
const emit = defineEmits<{ used: [] }>();

const voice = useVoiceStore();
const settings = useSettingsStore();
/** By then, the user would have said something. */
const PATIENCE = 5;

const now = shallowRef(Date.now());
const timer = window.setInterval(() => (now.value = Date.now()), 250);
onBeforeUnmount(() => window.clearInterval(timer));
const seconds = computed(() =>
  dictation.startedAt ? Math.max(0, Math.floor((now.value - dictation.startedAt) / 1000)) : 0,
);
const time = computed(() => `${Math.floor(seconds.value / 60)}:${String(seconds.value % 60).padStart(2, "0")}`);

const isWriting = computed(() => !dictation.isRecording && !dictation.isStarting);
const status = computed(() => {
  if (dictation.isStarting) return "Opening the microphone…";
  if (isWriting.value) return settings.voice.cleans === "clean" ? "Cleaning up…" : "Writing…";
  if (!dictation.hasSpoken)
    return seconds.value < PATIENCE ? "Speak now" : "Nothing heard yet. Is the right microphone on?";
  return dictation.notLive ? "Not live. Your words come at each pause." : "";
});

function use(what: (id: string) => void) {
  what(id);
  emit("used");
}
</script>

<template>
  <div class="bar">
    <IconButton :icon="X" label="Discard what you said" shortcut="Esc" @click="use(voice.cancel)" />
    <div class="middle">
      <VoiceWave :state="dictation.isRecording ? 'hears' : isWriting ? 'writes' : 'opens'" />
      <Transition name="status">
        <span v-if="status" :key="status" class="status" role="status" :title="dictation.notLive ?? undefined">
          {{ status }}
        </span>
      </Transition>
    </div>
    <template v-if="dictation.isRecording">
      <span class="time">{{ time }}</span>
      <IconButton :icon="Check" label="Done" :shortcut="shortcutLabel('D', { shift: true })" @click="use(voice.stop)" />
    </template>
  </div>
</template>

<style scoped>
.bar {
  display: flex;
  flex: 1;
  align-items: center;
  gap: var(--space-2);
  min-width: 0;
  animation: come 0.16s var(--ease-out);
}

.middle {
  position: relative;
  flex: 1;
  min-width: 0;
  height: var(--control-size);
}

.status {
  position: absolute;
  inset: 0 auto 0 0;
  display: flex;
  align-items: center;
  max-width: 100%;
  /* Covers the wave behind it, and lets it out again at the right. */
  padding-right: var(--space-6);
  background: linear-gradient(to left, transparent, var(--composer-surface) var(--space-4));
  color: var(--text-secondary);
  font-size: var(--text-small);
  white-space: nowrap;
}

.status-enter-active,
.status-leave-active {
  transition: opacity 0.22s var(--ease-out);
}

.status-enter-from,
.status-leave-to {
  opacity: 0;
}

.time {
  color: var(--text-secondary);
  font-size: var(--text-small);
  font-variant-numeric: tabular-nums;
}

@keyframes come {
  from {
    opacity: 0;
  }
}
</style>
