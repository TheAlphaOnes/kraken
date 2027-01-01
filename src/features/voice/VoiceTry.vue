<script setup lang="ts">
import { computed, onBeforeUnmount, shallowRef, useTemplateRef, watch } from "vue";
import { Microphone } from "reicon-vue";
import { useSettingsStore } from "../../lib/settings";
import Button from "../../ui/Button.vue";
import { countWords, isBusy, moodOf, useVoiceStore } from "./voice-store";
import VoiceBar from "./VoiceBar.vue";
import VoiceKraken from "./VoiceKraken.vue";

/** What the choices above do: with an example, and with the user's own voice. */
const settings = useSettingsStore();
const voice = useVoiceStore();
const ID = "voice-settings";

const HEARD = "उम, login page को, login page को ठीक कर दो";
/** What Sarvam made of it, first with every word and then cleaned up. */
const WRITTEN = {
  spoken: ["उम, लॉगिन पेज को, लॉगिन पेज को ठीक कर दो।", "लॉगिन पेज को ठीक कर दो।"],
  english: ["Um, fix the login page, fix the login page.", "Fix the login page."],
  mixed: ["उम, login page को, login page को ठीक कर दो।", "Login page को ठीक कर दो।"],
  latin: ["Um, login page ko, login page ko theek kar do.", "Login page ko theek kar do."],
} as const;
const example = computed(() => WRITTEN[settings.voice.writes][settings.voice.cleans === "clean" ? 1 : 0]);

const root = useTemplateRef<HTMLElement>("root");
const dictation = computed(() => voice.dictationOf(ID));
/** By turn, because a turn goes when it is written. */
const heard = shallowRef(new Map<number, string>());
const written = shallowRef<string[]>([]);
const isOwn = computed(() => !!dictation.value || written.value.length > 0);

function forget() {
  heard.value = new Map();
  written.value = [];
}
voice.writesTo(ID, { write: (text) => void (written.value = [...written.value, text]), discard: forget });
watch(
  () => dictation.value?.turns,
  (turns) => {
    if (turns?.length) heard.value = new Map([...heard.value, ...turns.map(({ id, words }) => [id, words] as const)]);
  },
);
// The answer to other choices would be another one.
watch(
  () => [settings.voice.language, settings.voice.writes, settings.voice.cleans],
  () => {
    voice.cancel(ID);
    forget();
  },
);
onBeforeUnmount(() => voice.cancel(ID));

function start() {
  voice.cancel(ID);
  void voice.start(ID);
  root.value?.focus();
}
</script>

<template>
  <div ref="root" class="try" tabindex="-1" @keydown.esc="voice.cancel(ID)">
    <dl class="lines">
      <dt>You say</dt>
      <dd class="heard">{{ isOwn ? [...heard.values()].join(" ") || "…" : HEARD }}</dd>
      <dt>You get</dt>
      <dd aria-live="polite">
        <Transition name="text" mode="out-in">
          <span :key="isOwn ? 'own' : example">{{ isOwn ? written.join(" ") || "…" : example }}</span>
        </Transition>
      </dd>
    </dl>
    <p v-if="dictation?.problem" class="problem" role="alert">{{ dictation.problem.message }}</p>
    <VoiceKraken v-if="dictation && isBusy(dictation)" :mood="moodOf(dictation)" :words="countWords(dictation)" />
    <div class="below">
      <VoiceBar
        v-if="dictation && isBusy(dictation)"
        :id="ID"
        :dictation="dictation"
        has-kraken
        @used="root?.focus()"
      />
      <Button v-else @click="start">
        <Microphone :size="14" aria-hidden="true" />
        {{ isOwn ? "Try again" : "Try it with your voice" }}
      </Button>
    </div>
  </div>
</template>

<style scoped>
.try {
  margin-block: var(--space-2);
  padding: var(--space-3);
  border-radius: var(--radius-large);
  outline: none;
  background: var(--bg-hover);
  font-size: var(--text-small);
}

.lines {
  display: grid;
  grid-template-columns: auto minmax(0, 1fr);
  gap: var(--space-2) var(--space-4);
  margin: 0;
}

dt {
  color: var(--text-tertiary);
}

dd {
  margin: 0;
  overflow-wrap: anywhere;
}

.heard {
  color: var(--text-secondary);
}

.problem {
  margin: var(--space-2) 0 0;
  color: var(--text-danger);
}

.below {
  display: flex;
  margin-top: var(--space-3);
}

.text-enter-active,
.text-leave-active {
  transition: opacity 0.16s var(--ease-out);
}

.text-enter-from,
.text-leave-to {
  opacity: 0;
}
</style>
