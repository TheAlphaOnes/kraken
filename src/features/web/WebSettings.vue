<script setup lang="ts">
import { storeToRefs } from "pinia";
import { nextTick, onMounted, shallowRef, useTemplateRef } from "vue";
import { User } from "reicon-vue";
import { useSettingsStore, type SearchEngine } from "../../lib/settings";
import Button from "../../ui/Button.vue";
import ChoiceGroup from "../../ui/ChoiceGroup.vue";
import ConfirmDialog from "../../ui/ConfirmDialog.vue";
import SettingRow from "../../ui/SettingRow.vue";
import { toAddress } from "./address";
import { webApi } from "./api";
import { useWebStore, type WebProfile } from "./web-store";

const ENGINES: { value: SearchEngine; label: string }[] = [
  { value: "duckduckgo", label: "DuckDuckGo" },
  { value: "google", label: "Google" },
  { value: "bing", label: "Bing" },
  { value: "brave", label: "Brave" },
];
const settings = useSettingsStore();
const web = useWebStore();
const { profiles, isManaging } = storeToRefs(web);
const list = useTemplateRef<InstanceType<typeof SettingRow>>("list");
onMounted(async () => {
  if (!isManaging.value) return;
  isManaging.value = false;
  await nextTick();
  (list.value?.$el as HTMLElement | undefined)?.scrollIntoView({ block: "center" });
});
/** What the user has to confirm. */
const asked = shallowRef<{ profile: WebProfile; isRemoval: boolean } | null>(null);
const busyId = shallowRef<string | null>();
/** What came of it, next to the profile. */
const outcome = shallowRef<{ id: string | null; text: string } | null>(null);

function describe({ id }: WebProfile) {
  if (busyId.value === id) return "Working…";
  if (outcome.value?.id === id) return outcome.value.text;
}

function setHome(event: Event) {
  const field = event.target as HTMLInputElement;
  settings.webHome = toAddress(field.value, settings.webSearch) ?? "";
  // Also when the setting is the same as before.
  field.value = settings.webHome;
}

function rename({ id, name }: WebProfile, event: Event) {
  const field = event.target as HTMLInputElement;
  const next = field.value.trim();
  if (id && next) web.renameProfile(id, next);
  else field.value = name;
}

async function confirm() {
  if (!asked.value) return;
  const { profile, isRemoval } = asked.value;
  const { id } = profile;
  asked.value = null;
  outcome.value = null;
  busyId.value = id;
  try {
    if (isRemoval && id) await web.removeProfile(id);
    else {
      await webApi.clear(id);
      outcome.value = { id, text: "Cleared. Reload the pages that are open." };
    }
  } catch (reason) {
    outcome.value = { id, text: `Could not ${isRemoval ? "remove" : "clear"} it: ${String(reason)}` };
  } finally {
    busyId.value = undefined;
  }
}
</script>

<template>
  <div>
    <SettingRow title="Search engine" description="For words in the address bar.">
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
    <SettingRow ref="list" title="Profiles" description="Each has its own logins, cookies and cache.">
      <Button @click="web.addProfile()">New profile</Button>
    </SettingRow>
    <div v-for="profile in profiles" :key="profile.id ?? ''" class="profile">
      <User class="icon" :size="16" aria-hidden="true" />
      <SettingRow :title="profile.name" :description="describe(profile)" class="row">
        <template v-if="profile.id" #title>
          <input
            class="name"
            type="text"
            :value="profile.name"
            maxlength="40"
            :aria-label="`Name of ${profile.name}`"
            autocomplete="off"
            spellcheck="false"
            @change="rename(profile, $event)"
            @keydown.enter="($event.target as HTMLInputElement).blur()"
          />
        </template>
        <span class="actions">
          <Button
            :disabled="busyId !== undefined"
            :aria-label="`Clear the data of ${profile.name}`"
            @click="asked = { profile, isRemoval: false }"
            >Clear data</Button
          >
          <Button
            v-if="profile.id"
            :disabled="busyId !== undefined"
            :aria-label="`Remove ${profile.name}`"
            @click="asked = { profile, isRemoval: true }"
            >Remove</Button
          >
        </span>
      </SettingRow>
    </div>
    <ConfirmDialog
      v-if="asked"
      :title="asked.isRemoval ? `Remove “${asked.profile.name}”?` : `Clear the data of “${asked.profile.name}”?`"
      :confirm-label="asked.isRemoval ? 'Remove' : 'Clear'"
      is-danger
      @confirm="confirm"
      @cancel="asked = null"
    >
      <template v-if="asked.isRemoval">
        Its logins, cookies and cache are deleted, and its pages close, in all projects.
      </template>
      <template v-else>
        You will be signed out of every site in this profile, in all projects. Your list of pages stays.
      </template>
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

.profile {
  display: flex;
  align-items: center;
  gap: var(--space-3);
}

.icon {
  flex: none;
  color: var(--text-tertiary);
}

.row {
  flex: 1;
  min-width: 0;
}

.actions {
  display: flex;
  gap: var(--space-2);
}

.name {
  width: min(220px, 100%);
  height: 24px;
  margin-left: calc(-1 * var(--space-2));
  padding-inline: var(--space-2);
  border: 0;
  border-radius: var(--radius-small);
  outline: none;
  background: none;
  color: var(--text-primary);
  font: inherit;
}

.name:hover {
  background: var(--bg-hover);
}

.name:focus {
  background: var(--bg-selected);
}

.home:focus {
  background: var(--bg-selected);
}

.home::placeholder {
  color: var(--text-tertiary);
}
</style>
