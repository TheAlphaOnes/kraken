<script setup lang="ts">
import { shallowRef } from "vue";
import SettingRow from "../../../ui/SettingRow.vue";
import Switch from "../../../ui/Switch.vue";
import { browserApi, type BrowserSettings } from "./api";

/** What the user chooses for the browsers of all chats. */
const emit = defineEmits<{ changed: [] }>();

const settings = shallowRef<BrowserSettings | null>(null);
const problem = shallowRef("");

const read = () =>
  browserApi.settings().then(
    (found) => (settings.value = found),
    (reason) => (problem.value = String(reason)),
  );
void read();

async function change(part: Partial<BrowserSettings>) {
  if (!settings.value) return;
  problem.value = "";
  // At once, because it is only a switch.
  settings.value = { ...settings.value, ...part };
  try {
    await browserApi.change(settings.value);
    emit("changed");
  } catch (reason) {
    problem.value = String(reason);
    await read();
  }
}
</script>

<template>
  <div v-if="settings">
    <SettingRow title="Show its window" description="Opens a real window too, so that you can work in it directly.">
      <Switch
        aria-label="Show its window"
        :model-value="settings.showsWindow"
        @update:model-value="change({ showsWindow: $event })"
      />
    </SettingRow>
    <SettingRow
      title="Stay signed in"
      description="New chats of all projects begin with the logins from before. agent-browser keeps them on this computer. Turn it off to remove them."
    >
      <Switch
        aria-label="Stay signed in"
        :model-value="settings.keepsLogins"
        @update:model-value="change({ keepsLogins: $event })"
      />
    </SettingRow>
  </div>
  <p v-if="problem" class="problem" role="alert">{{ problem }}</p>
</template>

<style scoped>
.problem {
  margin: var(--space-2) 0 0;
  color: var(--text-danger);
  font-size: 12px;
}
</style>
