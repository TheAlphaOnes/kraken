<script setup lang="ts">
import { computed, nextTick, onMounted, shallowRef, useTemplateRef } from "vue";
import { Check, ChevronDown, X } from "reicon-vue";
import { useSettingsStore, type VoiceSettings } from "../../lib/settings";
import Button from "../../ui/Button.vue";
import ChoiceGroup from "../../ui/ChoiceGroup.vue";
import ContextMenu from "../../ui/ContextMenu.vue";
import IconButton from "../../ui/IconButton.vue";
import SettingRow from "../../ui/SettingRow.vue";
import { voiceApi } from "./api";
import { LANGUAGES } from "./languages";
import { useVoiceStore } from "./voice-store";

const WRITES = [
  { value: "spoken", label: "As spoken" },
  { value: "english", label: "English" },
  { value: "mixed", label: "Mixed" },
  { value: "latin", label: "Latin" },
] as const;
const CLEANS = [
  { value: "none", label: "Off" },
  { value: "light", label: "Light" },
  { value: "clean", label: "Full" },
] as const;
/** Sarvam takes no more. */
const MOST_WORDS = 1000;
const LONGEST_WORD = 64;

const settings = useSettingsStore();
const voice = useVoiceStore();
const change = (next: Partial<VoiceSettings>) => (settings.voice = { ...settings.voice, ...next });

const root = useTemplateRef<HTMLElement>("root");
const keyField = useTemplateRef<HTMLInputElement>("keyField");
onMounted(async () => {
  if (!voice.isSettingUp) return;
  voice.isSettingUp = false;
  await nextTick();
  root.value?.scrollIntoView({ block: "center" });
  keyField.value?.focus({ preventScroll: true });
});

const key = shallowRef("");
const isSaving = shallowRef(false);
const problem = shallowRef<string | null>(null);
async function saveKey(next: string | null) {
  if (isSaving.value) return;
  problem.value = null;
  isSaving.value = true;
  try {
    await voice.saveKey(next);
    key.value = "";
  } catch (reason) {
    problem.value = String(reason);
  } finally {
    isSaving.value = false;
  }
}

const language = computed(() => LANGUAGES.find(({ value }) => value === settings.voice.language) ?? LANGUAGES[0]);
const menu = shallowRef<{ x: number; y: number } | null>(null);
let opener: HTMLElement | null = null;
const choices = LANGUAGES.map(({ value, label }) => ({
  label,
  startsGroup: value === "as-IN",
  run: () => change({ language: value }),
}));
const items = computed(() =>
  choices.map((item) => ({ ...item, icon: item.label === language.value.label ? Check : undefined })),
);
function openMenu(event: MouseEvent) {
  opener = event.currentTarget as HTMLElement;
  const { left, bottom } = opener.getBoundingClientRect();
  menu.value = { x: left, y: bottom + 4 };
}
function closeMenu(isCancelled: boolean) {
  menu.value = null;
  if (isCancelled) opener?.focus();
}

const word = shallowRef("");
const sounds = shallowRef("");
const wordField = useTemplateRef<HTMLInputElement>("wordField");
const query = shallowRef("");
const shown = computed(() => {
  const wanted = query.value.trim().toLowerCase();
  return settings.voice.words.filter(({ word, sounds }) => [word, ...sounds].join(" ").toLowerCase().includes(wanted));
});
function addWord() {
  const next = word.value.trim();
  if (!next) return;
  // The same word again gets the new sounds.
  const others = settings.voice.words.filter((entry) => entry.word.toLowerCase() !== next.toLowerCase());
  const heard = sounds.value.split(",").flatMap((sound) => sound.trim().slice(0, LONGEST_WORD) || []);
  change({ words: [{ word: next, sounds: heard.slice(0, 5) }, ...others].slice(0, MOST_WORDS) });
  word.value = sounds.value = query.value = "";
  wordField.value?.focus();
}
function removeWord(gone: string) {
  change({ words: settings.voice.words.filter((entry) => entry.word !== gone) });
  wordField.value?.focus();
}
</script>

<template>
  <div ref="root">
    <SettingRow
      title="Sarvam key"
      :description="
        voice.hasKey
          ? 'It is in the keychain of this computer. What you say goes to Sarvam, and they charge your account.'
          : 'What you say goes to Sarvam, which writes it down with your own key and charges your account. The key stays in the keychain of this computer.'
      "
    >
      <Button v-if="voice.hasKey" :disabled="isSaving" @click="saveKey(null)">Remove key</Button>
      <form v-else class="key" @submit.prevent="saveKey(key)">
        <input
          ref="keyField"
          v-model="key"
          class="input"
          type="password"
          aria-label="Sarvam key"
          placeholder="Paste your key"
          autocomplete="off"
        />
        <Button v-if="key.trim()" type="submit" variant="primary" :disabled="isSaving">
          {{ isSaving ? "Checking…" : "Save" }}
        </Button>
        <Button v-else @click="voiceApi.openKeyPage()">Get a key</Button>
      </form>
    </SettingRow>
    <p v-if="problem" class="problem" role="alert">{{ problem }}</p>
    <SettingRow title="You speak" description="Naming it helps with short messages.">
      <Button aria-haspopup="menu" @click="openMenu">
        {{ language.label }}
        <ChevronDown :size="12" aria-hidden="true" />
      </Button>
      <ContextMenu v-if="menu" v-bind="menu" :items="items" label="You speak" @close="closeMenu" />
    </SettingRow>
    <SettingRow
      title="Write it"
      description="Mixed leaves English words in English. Latin writes every language in Latin letters."
    >
      <ChoiceGroup
        :model-value="settings.voice.writes"
        :options="WRITES"
        label="Write it"
        @update:model-value="change({ writes: $event })"
      />
    </SettingRow>
    <SettingRow
      title="Clean up"
      description="Full leaves out “um”, repeated words and false starts. Light only corrects words from your dictionary. Off does neither."
    >
      <ChoiceGroup
        :model-value="settings.voice.cleans"
        :options="CLEANS"
        label="Clean up"
        @update:model-value="change({ cleans: $event })"
      />
    </SettingRow>
    <SettingRow
      title="Dictionary"
      description="Names and words that should be written your way. Add how they sound when they come out wrong."
    >
      <input
        v-if="settings.voice.words.length > 8"
        v-model="query"
        class="input search"
        type="text"
        placeholder="Search"
        aria-label="Search the dictionary"
        autocomplete="off"
        spellcheck="false"
        @keydown.esc="query = ''"
      />
    </SettingRow>
    <form class="entry" @submit.prevent="addWord">
      <input
        ref="wordField"
        v-model="word"
        class="input"
        type="text"
        :maxlength="LONGEST_WORD"
        placeholder="KrakenCode"
        aria-label="Word"
        autocomplete="off"
        spellcheck="false"
      />
      <input
        v-model="sounds"
        class="input sounds"
        type="text"
        placeholder="Sounds like: cracking code, crack and code"
        aria-label="Sounds like, separated by commas"
        autocomplete="off"
        spellcheck="false"
      />
      <Button type="submit" :disabled="!word.trim() || settings.voice.words.length >= MOST_WORDS">Add</Button>
    </form>
    <ul v-if="shown.length > 0" class="words" aria-label="Dictionary">
      <li v-for="entry in shown" :key="entry.word" class="entry word">
        <span class="name">{{ entry.word }}</span>
        <span class="heard">{{ entry.sounds.join(", ") }}</span>
        <IconButton small :icon="X" :label="`Remove ${entry.word}`" @click="removeWord(entry.word)" />
      </li>
    </ul>
    <p v-else-if="query" class="none">No word matches your search.</p>
  </div>
</template>

<style scoped>
.key {
  display: flex;
  gap: var(--space-2);
}

.input {
  width: 200px;
  min-width: 0;
  height: var(--control-size);
  padding-inline: var(--space-3);
  border: 0;
  border-radius: var(--radius-medium);
  outline: none;
  background: var(--bg-hover);
  color: var(--text-primary);
  font: inherit;
  font-size: var(--text-small);
}

.input:focus {
  background: var(--bg-selected);
}

.input::placeholder {
  color: var(--text-tertiary);
}

.problem,
.none {
  margin: 0;
  padding-block: var(--space-1);
  color: var(--text-danger);
  font-size: var(--text-small);
}

.none {
  color: var(--text-tertiary);
}

.entry {
  display: flex;
  align-items: center;
  gap: var(--space-2);
  padding-block: var(--space-1);
}

.sounds,
.heard {
  flex: 1;
}

.words {
  max-height: 260px;
  margin: 0;
  padding: 0;
  overflow-y: auto;
  list-style: none;
}

.word {
  font-size: var(--text-small);
}

.name {
  width: 200px;
  padding-inline: var(--space-3);
}

.name,
.heard {
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.heard {
  padding-inline: var(--space-3);
  color: var(--text-tertiary);
}
</style>
