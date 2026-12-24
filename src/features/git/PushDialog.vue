<script setup lang="ts">
import { computed, shallowRef } from "vue";
import ConfirmDialog from "../../ui/ConfirmDialog.vue";

/** Asks before something goes to the main branch, and offers another one. */
const { branch } = defineProps<{ branch: string }>();
/** With a name, a new branch is made first. */
const emit = defineEmits<{ push: [newBranch?: string]; cancel: [] }>();

const name = shallowRef("");
const wanted = computed(() => name.value.trim());
</script>

<template>
  <ConfirmDialog
    :title="`Push to “${branch}”?`"
    :confirm-label="wanted ? 'Push to the new branch' : `Push to ${branch}`"
    @confirm="emit('push', wanted || undefined)"
    @cancel="emit('cancel')"
  >
    <p class="text">This is the main branch. To let others look first, push to a new one.</p>
    <input
      v-model="name"
      class="field"
      type="text"
      placeholder="Name of a new branch (optional)"
      aria-label="Name of a new branch"
      autocomplete="off"
      autocapitalize="off"
      spellcheck="false"
      @keydown.enter.prevent="wanted && emit('push', wanted)"
    />
  </ConfirmDialog>
</template>

<style scoped>
.text {
  margin: 0 0 var(--space-3);
}

.field {
  width: 100%;
  height: var(--control-size);
  padding-inline: var(--space-3);
  border: 1px solid var(--border-default);
  border-radius: var(--radius-medium);
  background: var(--bg-hover);
  color: var(--text-primary);
  font: inherit;
}

.field::placeholder {
  color: var(--text-tertiary);
}
</style>
