<script setup lang="ts">
import { computed, nextTick, shallowRef, useId, useTemplateRef, watch } from "vue";
import { Check, ChevronDown, Magnifier } from "reicon-vue";
import { usePopup } from "../../ui/use-popup";
import { gitOf } from "../project/git-api";

/** The branch that a pull request goes into. */
const { folder, branch } = defineProps<{ folder: string; branch: string }>();
const base = defineModel<string>({ required: true });

const id = useId();
const root = useTemplateRef<HTMLElement>("root");
const button = useTemplateRef<HTMLElement>("button");
const field = useTemplateRef<HTMLInputElement>("field");
const list = useTemplateRef<HTMLElement>("list");
const { isOpen, open, leave, handleFocusOut } = usePopup(root, () => button.value?.focus());

const names = shallowRef<string[]>([]);
const query = shallowRef("");
const problem = shallowRef("");
const activeIndex = shallowRef(0);
const options = computed(() =>
  names.value.filter((name) => name.toLowerCase().includes(query.value.trim().toLowerCase())),
);
watch(query, () => (activeIndex.value = 0));
watch(activeIndex, () => list.value?.querySelector("[aria-selected=true]")?.scrollIntoView({ block: "nearest" }), {
  flush: "post",
});

async function show() {
  open();
  query.value = "";
  problem.value = "";
  activeIndex.value = 0;
  await nextTick();
  field.value?.focus();
  try {
    const branches = await gitOf(folder).branches();
    // GitHub wants the name without the one of the server.
    const all = branches.map(({ name, isRemote }) => (isRemote ? name.slice(name.indexOf("/") + 1) : name));
    names.value = [...new Set([base.value, ...all])].filter((name) => name && name !== branch);
  } catch (reason) {
    problem.value = String(reason);
  }
}

function choose(name: string) {
  base.value = name;
  leave();
}

function handleKey(event: KeyboardEvent) {
  if (event.isComposing) return;
  const count = options.value.length;
  const step = event.key === "ArrowDown" ? 1 : event.key === "ArrowUp" ? -1 : 0;
  if (step !== 0 && count > 0) activeIndex.value = (activeIndex.value + step + count) % count;
  else if (event.key === "Enter" && options.value[activeIndex.value]) choose(options.value[activeIndex.value]);
  else return;
  event.preventDefault();
}
</script>

<template>
  <div
    ref="root"
    class="picker"
    @focusout="handleFocusOut"
    @keydown="isOpen && $event.stopPropagation()"
    @keydown.esc.prevent="isOpen && leave()"
  >
    <button
      ref="button"
      type="button"
      class="quiet base"
      aria-haspopup="listbox"
      :aria-expanded="isOpen"
      title="The branch it goes into"
      @click="isOpen ? leave() : show()"
    >
      <span class="name">{{ base || "…" }}</span>
      <ChevronDown :size="12" aria-hidden="true" />
    </button>
    <Transition name="menu">
      <div v-if="isOpen" class="menu">
        <label class="search">
          <Magnifier :size="14" aria-hidden="true" />
          <input
            ref="field"
            v-model="query"
            class="field"
            type="text"
            role="combobox"
            placeholder="Search branches"
            aria-label="Search branches"
            aria-expanded="true"
            :aria-controls="id"
            :aria-activedescendant="options.length > 0 ? `${id}-${activeIndex}` : undefined"
            autocomplete="off"
            spellcheck="false"
            @keydown="handleKey"
          />
        </label>
        <p v-if="problem" class="note" role="alert">{{ problem }}</p>
        <div :id="id" ref="list" class="list" role="listbox" aria-label="Branches" @mousedown.prevent>
          <div
            v-for="(name, i) in options"
            :id="`${id}-${i}`"
            :key="name"
            class="option"
            :class="{ active: i === activeIndex }"
            role="option"
            :aria-selected="i === activeIndex"
            @mousemove="activeIndex = i"
            @click="choose(name)"
          >
            <span class="name">{{ name }}</span>
            <Check v-if="name === base" class="check" :size="14" aria-hidden="true" />
          </div>
          <p v-if="options.length === 0 && !problem" class="note">No branch has this name.</p>
        </div>
      </div>
    </Transition>
  </div>
</template>

<style scoped src="../../ui/picker-menu.css"></style>
<style scoped>
.base {
  color: var(--text-primary);
}

.menu {
  top: calc(100% + var(--space-1));
  bottom: auto;
  left: 0;
  width: 256px;
  transform-origin: top left;
}

.search {
  display: flex;
  align-items: center;
  gap: var(--space-2);
  height: var(--control-size);
  padding-inline: var(--space-2);
  color: var(--text-tertiary);
}

.field {
  flex: 1;
  min-width: 0;
  padding: 0;
  border: 0;
  outline: none;
  background: none;
  color: var(--text-primary);
  font: inherit;
}

.field::placeholder {
  color: var(--text-tertiary);
}

.list {
  max-height: 280px;
  overflow-y: auto;
  overscroll-behavior: contain;
}
</style>
