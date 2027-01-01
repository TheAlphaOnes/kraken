<script setup lang="ts">
import { shallowRef, useId } from "vue";
import { Add } from "reicon-vue";
import Button from "../../ui/Button.vue";
import ConfirmDialog from "../../ui/ConfirmDialog.vue";
import ThemeEditor from "./ThemeEditor.vue";
import type { Theme } from "./theme-file";
import { useThemesStore } from "./themes-store";

const store = useThemesStore();
const name = useId();
const isEditing = shallowRef(false);
const removing = shallowRef<Theme | null>(null);

const tokens = ({ colors }: Theme) =>
  Object.fromEntries(Object.entries(colors).map(([token, color]) => [`--${token}`, color]));

function choose(theme: Theme) {
  store.choose(theme);
  isEditing.value = false;
}

function create() {
  store.create(store.current);
  isEditing.value = true;
}

function confirmRemoval() {
  if (removing.value) store.remove(removing.value);
  removing.value = null;
  isEditing.value = false;
}
</script>

<template>
  <div class="picker">
    <fieldset class="themes" aria-label="Theme">
      <label v-for="theme in store.themes" :key="theme.name" class="theme">
        <input
          class="input"
          type="radio"
          :name="name"
          :value="theme.name"
          :checked="theme.name === store.current.name"
          @change="choose(theme)"
        />
        <!-- The attribute and the style give the picture the theme's own colors. -->
        <span class="picture" :data-base="theme.base" :style="tokens(theme)" aria-hidden="true">
          <span class="page">
            <span class="line strong" />
            <span class="line" />
            <span class="line accent" />
          </span>
        </span>
        <span class="name">{{ theme.name }}</span>
      </label>
      <button
        type="button"
        class="theme new"
        :title="`Starts with the colors of ${store.current.name}`"
        @click="create"
      >
        <span class="picture"><Add :size="18" aria-hidden="true" /></span>
        <span class="name">New theme</span>
      </button>
    </fieldset>

    <div class="actions">
      <template v-if="store.isCustom(store.current)">
        <Button @click="isEditing = !isEditing">{{ isEditing ? "Done" : `Edit ${store.current.name}` }}</Button>
        <Button @click="removing = store.current">Delete</Button>
      </template>
      <Button @click="store.loadFile">Load a theme file</Button>
    </div>
    <p v-if="store.problem" class="problem" role="alert">{{ store.problem }}</p>
    <ThemeEditor v-if="isEditing && store.isCustom(store.current)" :theme="store.current" />

    <ConfirmDialog
      v-if="removing"
      title="Delete this theme?"
      is-danger
      confirm-label="Delete theme"
      @confirm="confirmRemoval"
      @cancel="removing = null"
    >
      You cannot get <strong>{{ removing.name }}</strong> back.
    </ConfirmDialog>
  </div>
</template>

<style scoped>
.picker {
  display: grid;
  grid-template-columns: minmax(0, 1fr);
  justify-items: start;
  gap: var(--space-3);
  width: 100%;
  min-width: 0;
}

.themes {
  display: flex;
  flex-wrap: wrap;
  gap: var(--space-4);
  box-sizing: border-box;
  width: 100%;
  min-width: 0;
  margin: 0;
  /* Room for the ring of the chosen theme, which is drawn outside the card. */
  padding: 0 0 0 4px;
  border: 0;
}

.theme {
  position: relative;
  display: grid;
  gap: var(--space-2);
  /* A narrow column, such as with both sidebars open, shrinks the cards instead of cutting them. */
  width: 112px;
  max-width: 100%;
  min-width: 0;
  color: var(--text-secondary);
  font-size: var(--text-small);
}

.theme:hover,
.theme:has(:checked) {
  color: var(--text-primary);
}

.input {
  position: absolute;
  inset: 0;
  width: 100%;
  height: 100%;
  margin: 0;
  opacity: 0;
}

.picture {
  display: block;
  height: 68px;
  padding: 8px 0 0 24px;
  border-radius: var(--radius-medium);
  background: var(--bg-root);
  box-shadow: 0 0 0 1px var(--border-default);
  overflow: hidden;
  transition: box-shadow var(--duration-fast) var(--ease-out);
}

.theme:hover .picture {
  box-shadow: 0 0 0 1px var(--border-strong);
}

.theme:has(:checked) .picture {
  box-shadow: 0 0 0 2px var(--accent);
}

.theme:has(:focus-visible) .picture {
  outline: 2px solid var(--focus-ring);
  outline-offset: 2px;
}

.page {
  display: grid;
  align-content: start;
  gap: 6px;
  height: 100%;
  padding: 10px;
  border-radius: var(--radius-small) 0 0;
  background: var(--bg-panel);
  box-shadow: 0 0 0 1px var(--border-default);
}

.line {
  width: 80%;
  height: 3px;
  border-radius: 2px;
  background: var(--text-tertiary);
}

.strong {
  width: 50%;
  background: var(--text-primary);
}

.accent {
  width: 30%;
  background: var(--accent);
}

.name {
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.new {
  padding: 0;
  border: 0;
  background: none;
  text-align: left;
}

.new .picture {
  display: grid;
  place-items: center;
  padding: 0;
  background: var(--bg-hover);
}

.actions {
  display: flex;
  flex-wrap: wrap;
  gap: var(--space-2);
}

.problem {
  margin: 0;
  color: var(--text-danger);
  font-size: var(--text-small);
}
</style>
