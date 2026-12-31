<script setup lang="ts">
import { X } from "reicon-vue";
import Button from "../../ui/Button.vue";
import IconButton from "../../ui/IconButton.vue";
import { useVoiceStore, type Dictation } from "./voice-store";

/** Why a dictation was not written, and what to do about it. */
const { id, dictation } = defineProps<{ id: string; dictation: Dictation }>();
const emit = defineEmits<{ discarded: [] }>();

const voice = useVoiceStore();

function discard() {
  voice.cancel(id);
  emit("discarded");
}
</script>

<template>
  <div v-if="dictation.problem" class="voice-problem" role="alert">
    <p>{{ dictation.problem.message }}</p>
    <span class="ways">
      <Button v-if="dictation.problem.needsKey" @click="voice.isSettingUp = true">Open settings</Button>
      <Button v-else-if="dictation.turns.length > 0" @click="voice.retry(id)">Try again</Button>
      <IconButton small :icon="X" label="Discard" @click="discard" />
    </span>
  </div>
</template>

<style scoped>
.voice-problem {
  display: flex;
  flex-wrap: wrap;
  align-items: start;
  justify-content: space-between;
  gap: var(--space-2);
  padding: var(--space-2) var(--space-2) 0 var(--space-4);
  color: var(--text-danger);
  font-size: var(--text-small);
  overflow-wrap: anywhere;
}

p {
  flex: 1 1 140px;
  margin: 0;
}

.ways {
  display: flex;
  flex: none;
  align-items: center;
  gap: var(--space-2);
  margin-left: auto;
  color: var(--text-primary);
}
</style>
