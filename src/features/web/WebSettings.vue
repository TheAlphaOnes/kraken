<script setup lang="ts">
import { shallowRef } from "vue";
import { useSettingsStore, type SearchEngine } from "../../lib/settings";
import Button from "../../ui/Button.vue";
import ChoiceGroup from "../../ui/ChoiceGroup.vue";
import ConfirmDialog from "../../ui/ConfirmDialog.vue";
import SettingRow from "../../ui/SettingRow.vue";
import { toAddress } from "./address";
import { webApi } from "./api";

const ENGINES: { value: SearchEngine; label: string }[] = [
  { value: "duckduckgo", label: "DuckDuckGo" },
  { value: "google", label: "Google" },
  { value: "bing", label: "Bing" },
  { value: "brave", label: "Brave" },
];
const CLEAR = "Signs you out of the sites in the Web view.";

const settings = useSettingsStore();
const isAsking = shallowRef(false);
const isClearing = shallowRef(false);
const outcome = shallowRef(CLEAR);

function setHome(event: Event) {
  const field = event.target as HTMLInputElement;
  settings.webHome = toAddress(field.value, settings.webSearch) ?? "";
  // Also when the setting is the same as before.
  field.value = settings.webHome;
}

async function clear() {
  isAsking.value = false;
  isClearing.value = true;
  try {
    await webApi.clear();
    outcome.value = "Cleared. Reload the pages that are open.";
  } catch (reason) {
    outcome.value = `Could not clear it: ${String(reason)}`;
  } finally {
    isClearing.value = false;
  }
}
</script>

<template>
  <div>
    <SettingRow title="Search engine" description="For words that you type in the address bar.">
      <ChoiceGroup v-model="settings.webSearch" :options="ENGINES" label="Search engine" />
    </SettingRow>
    <SettingRow title="New page opens" description="An address, or nothing for an empty page.">
      <input
        class="home"
        type="text"
        :value="settings.webHome"
        aria-label="New page opens"
        placeholder="Empty page"
        autocomplete="off"
        autocapitalize="off"
        spellcheck="false"
        @change="setHome"
      />
    </SettingRow>
    <SettingRow title="Cookies, logins and cache" :description="outcome">
      <Button :disabled="isClearing" @click="isAsking = true">Clear</Button>
    </SettingRow>
    <ConfirmDialog
      v-if="isAsking"
      title="Clear cookies, logins and cache?"
      confirm-label="Clear"
      is-danger
      @confirm="clear"
      @cancel="isAsking = false"
    >
      You will be signed out of every site in the Web view, in all projects. Your list of pages stays.
    </ConfirmDialog>
  </div>
</template>

<style scoped>
.home {
  width: 220px;
  min-width: 0;
  height: 28px;
  padding-inline: var(--space-3);
  border: 0;
  border-radius: var(--radius-medium);
  outline: none;
  background: var(--bg-hover);
  color: var(--text-primary);
  font: inherit;
  text-overflow: ellipsis;
}

.home:focus {
  background: var(--bg-selected);
}

.home::placeholder {
  color: var(--text-tertiary);
}
</style>
