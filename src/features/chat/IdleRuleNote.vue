<script setup lang="ts">
import { computed, nextTick, shallowRef, useId, useTemplateRef, watch } from "vue";
import { Clock } from "reicon-vue";
import { useClock } from "../../lib/clock";
import Button from "../../ui/Button.vue";
import { usePopup } from "../../ui/use-popup";
import type { IdleRule } from "./chat-file";

/** In the line above the message box: what the agent looks at when nothing happens in the chat. */
const { rule, runsAt } = defineProps<{ rule?: IdleRule; runsAt?: number; canRun: boolean }>();
const emit = defineEmits<{ set: [rule: IdleRule | undefined]; run: []; close: [] }>();
/** Its page is open. */
const isWriting = defineModel<boolean>("isWriting", { required: true });

const LONGEST = 24 * 60;
const text = shallowRef("");
const minutes = shallowRef<number | "">(5);
const id = useId();
const root = useTemplateRef<HTMLElement>("root");
const field = useTemplateRef<HTMLTextAreaElement>("field");
const { isOpen, open, leave, handleFocusOut } = usePopup(root, () => emit("close"));
const isValid = computed(
  () =>
    text.value.trim() !== "" &&
    Number.isInteger(minutes.value) &&
    Number(minutes.value) >= 1 &&
    Number(minutes.value) <= LONGEST,
);

const now = useClock(() => runsAt !== undefined);
const summary = computed(() => {
  if (!rule) return "When idle";
  if (runsAt === undefined) return `Idle ${rule.minutes} min`;
  const seconds = Math.max(0, Math.ceil((runsAt - now.value) / 1000));
  return `Idle in ${Math.floor(seconds / 60)}:${String(seconds % 60).padStart(2, "0")}`;
});

function write() {
  text.value = rule?.text ?? "";
  minutes.value = rule?.minutes ?? 5;
}

function save() {
  if (!isValid.value) return;
  emit("set", { text: text.value.trim(), minutes: Number(minutes.value) });
  leave();
}

/** Not the Enter that ends a word of an input method. */
function saveByKey(event: KeyboardEvent) {
  if (event.isComposing) return;
  event.preventDefault();
  save();
}

function run() {
  emit("run");
  leave();
}

function remove() {
  emit("set", undefined);
  leave();
}

// The command opens it too.
watch(
  isWriting,
  async (isShown) => {
    if (!isShown) return;
    write();
    open();
    await nextTick();
    field.value?.focus();
  },
  { immediate: true },
);
watch(isOpen, (isShown) => (isWriting.value = isShown));
</script>

<template>
  <div ref="root" class="picker idle" @focusout="handleFocusOut" @keydown.esc.stop.prevent="leave">
    <button
      type="button"
      class="quiet"
      :aria-expanded="isOpen"
      :aria-controls="id"
      :title="rule ? `When idle: ${rule.text}` : undefined"
      @click="isOpen ? leave() : (isWriting = true)"
    >
      <Clock :size="14" aria-hidden="true" />
      {{ summary }}
    </button>
    <Transition name="menu">
      <form v-if="isOpen" :id="id" class="menu" aria-label="When idle" @submit.prevent="save">
        <textarea
          ref="field"
          v-model="text"
          class="field text"
          rows="3"
          placeholder="If the feature is done, build and install"
          aria-label="What the agent does when idle, and on what condition"
          @keydown.enter.exact="saveByKey"
        />
        <div class="row">
          <label class="time">
            After
            <input
              v-model.number="minutes"
              class="field minutes"
              type="number"
              min="1"
              :max="LONGEST"
              aria-label="Minutes"
            />
            min idle
          </label>
          <template v-if="rule">
            <button type="button" class="quiet" @click="remove">Remove</button>
            <button v-if="canRun" type="button" class="quiet" @click="run">Ask now</button>
          </template>
          <Button class="save" type="submit" :disabled="!isValid">Save</Button>
        </div>
      </form>
    </Transition>
  </div>
</template>

<style scoped src="../../ui/picker-menu.css"></style>
<style scoped>
.idle {
  flex: none;
  margin-left: auto;
}

/* Only the first one goes to the end of the line. */
.idle ~ :deep(*) {
  margin-left: 0;
}

.quiet {
  flex: none;
  font-variant-numeric: tabular-nums;
}

.menu {
  right: 0;
  width: min(360px, 100cqw - 2 * var(--space-6));
  transform-origin: bottom right;
}

.field {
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

.text {
  display: block;
  width: 100%;
  padding: var(--space-2);
  line-height: 20px;
  resize: none;
}

.row {
  display: flex;
  flex-wrap: wrap;
  justify-content: end;
  align-items: center;
}

.time {
  margin-right: auto;
  padding-left: var(--space-2);
  color: var(--text-secondary);
  white-space: nowrap;
}

.minutes {
  width: 40px;
  height: 24px;
  border-radius: var(--radius-small);
  background: var(--bg-selected);
  text-align: center;
  appearance: textfield;
}

.minutes::-webkit-inner-spin-button {
  display: none;
}

.minutes:focus-visible {
  box-shadow: 0 0 0 1px var(--border-strong);
}

.save {
  --control-size: 28px;
  --hit-target: 28px;
}
</style>
