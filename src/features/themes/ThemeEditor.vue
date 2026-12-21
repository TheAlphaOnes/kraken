<script setup lang="ts">
import { computed, shallowRef, useId, watch } from "vue";
import { Undo } from "reicon-vue";
import { themeRevision } from "../../lib/theme";
import ChoiceGroup from "../../ui/ChoiceGroup.vue";
import IconButton from "../../ui/IconButton.vue";
import { MAIN_COLORS, withColor, type BaseTheme, type MainColor, type Theme } from "./theme-file";
import { useThemesStore } from "./themes-store";

/** The theme in use, so that every change shows at once in the whole app. */
const { theme } = defineProps<{ theme: Theme }>();

const BASES = [
  { value: "kraken", label: "Kraken" },
  { value: "black", label: "Black" },
] as const;

const store = useThemesStore();
const nameId = useId();
const name = shallowRef(theme.name);
const problem = shallowRef<string | null>(null);

watch(
  () => theme.name,
  (next) => (name.value = next),
);

const base = computed({
  get: () => theme.base,
  set: (next: BaseTheme) => store.update(theme, { ...theme, base: next }),
});

const rows = computed(() => {
  void themeRevision.value; // The page knows the colors that come from the base.
  const style = getComputedStyle(document.documentElement);
  return MAIN_COLORS.map(({ token, label }) => ({
    token,
    label,
    color: (theme.colors[token] ?? style.getPropertyValue(`--${token}`).trim()).slice(0, 7),
    isChanged: token in theme.colors,
  }));
});

function setColor(token: MainColor, event: Event) {
  const input = event.target as HTMLInputElement;
  const typed = input.value.trim();
  const color = typed.startsWith("#") ? typed : `#${typed}`;
  if (/^#[0-9a-f]{6}$/i.test(color)) store.update(theme, withColor(theme, token, color.toLowerCase()));
  else input.value = rows.value.find((row) => row.token === token)?.color ?? "";
}

function rename() {
  problem.value = store.rename(theme, name.value.trim());
  if (problem.value) name.value = theme.name;
}
</script>

<template>
  <div class="editor">
    <div class="line">
      <label class="label" :for="nameId">Name</label>
      <input
        :id="nameId"
        v-model="name"
        class="field name"
        type="text"
        autocomplete="off"
        spellcheck="false"
        @change="rename"
        @keydown.enter="($event.target as HTMLElement).blur()"
      />
    </div>
    <p v-if="problem" class="problem" role="alert">{{ problem }}</p>
    <div class="line">
      <span class="label">Built on</span>
      <ChoiceGroup v-model="base" :options="BASES" label="Built on" />
    </div>
    <div class="colors">
      <div v-for="row in rows" :key="row.token" class="line">
        <span class="label">{{ row.label }}</span>
        <span class="color">
          <IconButton
            v-if="row.isChanged"
            small
            :icon="Undo"
            :label="`Use the color of the base for ${row.label.toLowerCase()}`"
            @click="store.update(theme, withColor(theme, row.token, null))"
          />
          <input
            class="field code"
            type="text"
            :value="row.color"
            :aria-label="`${row.label}, as a color code`"
            maxlength="7"
            spellcheck="false"
            @change="setColor(row.token, $event)"
          />
          <span class="swatch" :style="{ background: row.color }">
            <input type="color" :value="row.color" :aria-label="row.label" @input="setColor(row.token, $event)" />
          </span>
        </span>
      </div>
    </div>
  </div>
</template>

<style scoped>
.editor {
  display: grid;
  gap: var(--space-2);
  width: 100%;
  padding: var(--space-3) var(--space-4);
  border-radius: var(--radius-large);
  background: var(--bg-hover);
  font-size: var(--text-small);
}

.line {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: var(--space-3);
  min-height: 32px;
}

.colors {
  display: grid;
  grid-template-columns: repeat(auto-fit, minmax(210px, 1fr));
  gap: 0 var(--space-6);
}

.label {
  color: var(--text-secondary);
}

.field {
  height: 28px;
  padding: 0 var(--space-2);
  border: 0;
  border-radius: var(--radius-small);
  outline: none;
  background: var(--bg-hover);
  color: var(--text-primary);
  font: inherit;
}

.field:focus {
  background: var(--bg-selected);
}

.name {
  width: 180px;
}

.code {
  width: 76px;
  font-family: var(--font-mono);
  font-size: 12px;
}

.color {
  display: flex;
  align-items: center;
  gap: var(--space-2);
}

.swatch {
  position: relative;
  width: 24px;
  height: 24px;
  border-radius: var(--radius-small);
  box-shadow: inset 0 0 0 1px var(--border-strong);
}

.swatch:focus-within {
  outline: 2px solid var(--focus-ring);
  outline-offset: 2px;
}

.swatch input {
  position: absolute;
  inset: 0;
  width: 100%;
  height: 100%;
  margin: 0;
  padding: 0;
  opacity: 0;
}

.problem {
  margin: 0;
  color: var(--text-danger);
}
</style>
