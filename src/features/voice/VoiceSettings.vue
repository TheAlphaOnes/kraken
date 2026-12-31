<script setup lang="ts">
import { computed, nextTick, shallowRef, useTemplateRef, watch } from "vue";
import { Check, X } from "reicon-vue";
import { shortcutLabel } from "../../lib/platform";
import { useSettingsStore, type VoiceSettings } from "../../lib/settings";
import Button from "../../ui/Button.vue";
import ChoiceGroup from "../../ui/ChoiceGroup.vue";
import MenuPicker from "../../ui/MenuPicker.vue";
import SettingRow from "../../ui/SettingRow.vue";
import { voiceApi } from "./api";
import { LANGUAGES } from "./languages";
import { useVoiceStore } from "./voice-store";
import VoiceTry from "./VoiceTry.vue";

const SPOKEN = LANGUAGES.map((language) => ({ ...language, startsGroup: language.value === "as-IN" }));
const WRITES = [
  { value: "spoken", label: "The language I speak" },
  { value: "english", label: "English, translated" },
  { value: "mixed", label: "Mixed, English words in English" },
  { value: "latin", label: "Latin letters, such as Hinglish" },
] as const;
const CLEANS = [
  { value: "none", label: "Off" },
  { value: "light", label: "Light" },
  { value: "clean", label: "Full" },
] as const;
const CLEANS_WHAT = {
  none: "Every word stays as it was heard.",
  light: "Corrects only the words of your dictionary.",
  clean: "Leaves out “um”, repeated words and what you took back.",
};
/** Sarvam takes no more. */
const MOST_WORDS = 1000;
const LONGEST_WORD = 64;
/** More than these need a search. */
const MANY = 24;

const settings = useSettingsStore();
const voice = useVoiceStore();
const change = (next: Partial<VoiceSettings>) => (settings.voice = { ...settings.voice, ...next });

const root = useTemplateRef<HTMLElement>("root");
const keyField = useTemplateRef<HTMLInputElement>("keyField");
// Also when the settings are open already.
watch(
  () => voice.isSettingUp,
  async (isSettingUp) => {
    if (!isSettingUp) return;
    voice.isSettingUp = false;
    await nextTick();
    root.value?.scrollIntoView({ block: "center" });
    keyField.value?.focus({ preventScroll: true });
  },
  { immediate: true },
);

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

const word = shallowRef("");
const wordField = useTemplateRef<HTMLInputElement>("wordField");
const words = computed(() => settings.voice.words);
/** The field also searches, so that nobody adds a word twice. */
const shown = computed(() => {
  const wanted = word.value.trim().toLowerCase();
  if (!wanted || words.value.length <= MANY) return words.value;
  return words.value.filter((one) => one.toLowerCase().includes(wanted));
});
const isFull = computed(() => words.value.length >= MOST_WORDS);

function addWords() {
  const added = word.value.split(",").flatMap((one) => one.trim().slice(0, LONGEST_WORD) || []);
  if (added.length === 0 || isFull.value) return;
  // The same word again gets the new spelling.
  const next = new Map(added.map((one) => [one.toLowerCase(), one]));
  const others = words.value.filter((one) => !next.has(one.toLowerCase()));
  change({ words: [...next.values(), ...others].slice(0, MOST_WORDS) });
  word.value = "";
}
function removeWord(gone: string) {
  change({ words: words.value.filter((one) => one !== gone) });
  wordField.value?.focus();
}
</script>

<template>
  <div ref="root">
    <SettingRow
      title="Sarvam key"
      :description="
        voice.hasKey
          ? 'In the keychain of this computer. Sarvam hears what you say and charges your account.'
          : 'Sarvam writes down what you say, with your own key. The key stays in the keychain of this computer.'
      "
    >
      <template v-if="voice.hasKey">
        <span class="connected"><Check :size="14" aria-hidden="true" />Connected</span>
        <Button :disabled="isSaving" @click="saveKey(null)">Remove</Button>
      </template>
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
          {{ isSaving ? "Checking…" : "Connect" }}
        </Button>
        <Button v-else @click="voiceApi.openKeyPage()">Get a key</Button>
      </form>
    </SettingRow>
    <p v-if="problem" class="problem" role="alert">{{ problem }}</p>

    <template v-if="voice.hasKey">
      <SettingRow
        title="Shortcut"
        description="Speaks into the scratchpad when you are in it, else into the chat. Press again to finish, or hold the microphone."
      >
        <kbd class="keys">{{ shortcutLabel("D", { shift: true }) }}</kbd>
      </SettingRow>
      <SettingRow title="I speak" description="Naming the language helps with short messages.">
        <MenuPicker
          :model-value="settings.voice.language"
          :options="SPOKEN"
          label="I speak"
          @update:model-value="change({ language: $event })"
        />
      </SettingRow>
      <SettingRow title="Write it in">
        <MenuPicker
          :model-value="settings.voice.writes"
          :options="WRITES"
          label="Write it in"
          @update:model-value="change({ writes: $event })"
        />
      </SettingRow>
      <SettingRow title="Clean up" :description="CLEANS_WHAT[settings.voice.cleans]">
        <ChoiceGroup
          :model-value="settings.voice.cleans"
          :options="CLEANS"
          label="Clean up"
          @update:model-value="change({ cleans: $event })"
        />
      </SettingRow>
      <VoiceTry />
      <SettingRow title="Dictionary" description="Names and words to write your way, such as KrakenCode.">
        <form @submit.prevent="addWords">
          <input
            ref="wordField"
            v-model="word"
            class="input"
            type="text"
            :placeholder="isFull ? 'The dictionary is full' : 'Add a word, then Enter'"
            aria-label="Add a word to the dictionary"
            autocomplete="off"
            spellcheck="false"
            @keydown.esc="word = ''"
          />
        </form>
      </SettingRow>
      <TransitionGroup v-if="shown.length > 0" tag="ul" name="word" class="words" aria-label="Dictionary">
        <li v-for="one in shown" :key="one" class="word">
          <span class="name">{{ one }}</span>
          <button type="button" class="remove" :aria-label="`Remove ${one}`" title="Remove" @click="removeWord(one)">
            <X :size="12" aria-hidden="true" />
          </button>
        </li>
      </TransitionGroup>
      <p v-else-if="words.length > 0" class="none">Not in the dictionary yet. Press Enter to add it.</p>
    </template>
  </div>
</template>

<style scoped>
.key {
  display: flex;
  gap: var(--space-2);
}

.connected {
  display: flex;
  align-items: center;
  gap: var(--space-1);
  margin-right: calc(-1 * var(--space-3));
  color: var(--text-success);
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

.keys {
  color: var(--text-secondary);
  font: inherit;
  letter-spacing: 0.04em;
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

.words {
  display: flex;
  flex-wrap: wrap;
  gap: 6px;
  max-height: 200px;
  margin: 0;
  padding: var(--space-1) 0 var(--space-2);
  overflow-y: auto;
  list-style: none;
}

.word {
  display: flex;
  align-items: center;
  max-width: 100%;
  height: 26px;
  padding-left: var(--space-3);
  border-radius: var(--radius-medium);
  background: var(--bg-hover);
  font-size: var(--text-small);
}

.name {
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.remove {
  display: grid;
  place-items: center;
  width: 26px;
  height: 26px;
  padding: 0;
  border: 0;
  border-radius: var(--radius-medium);
  background: none;
  color: var(--text-tertiary);
}

.remove:hover {
  color: var(--text-danger);
}

.word-enter-active {
  transition:
    opacity 0.22s var(--ease-out),
    transform 0.22s var(--ease-out);
}

.word-enter-from {
  opacity: 0;
  transform: translateY(4px);
}
</style>
