<script setup lang="ts">
import { computed, onBeforeUnmount, onMounted, shallowRef, useTemplateRef } from "vue";
import { ArrowLeft } from "reicon-vue";
import { hasMainModifier } from "../../../lib/platform";
import Button from "../../../ui/Button.vue";
import ConfirmDialog from "../../../ui/ConfirmDialog.vue";
import IconButton from "../../../ui/IconButton.vue";
import { useProjectStore } from "../../project/project-store";
import { AGENTS, useInstructionsStore, type FileName, type Template } from "./instructions-store";

/** One text: a file of the project, which the user saves, or a template, which is kept at once. */
const { shown } = defineProps<{ shown: FileName | Template }>();
const emit = defineEmits<{ close: []; show: [template: Template] }>();

const projects = useProjectStore();
const instructions = useInstructionsStore();
const name = useTemplateRef<HTMLInputElement>("name");
const field = useTemplateRef<HTMLTextAreaElement>("field");
const isDeleting = shallowRef(false);
/** The file is another one than the user began with. */
const isChanged = shallowRef(false);

const file = computed(() => (typeof shown === "string" ? shown : null));
const template = computed(() => (typeof shown === "string" ? null : shown));

const text = computed({
  get: () => {
    if (template.value) return template.value.text;
    const name = file.value ?? AGENTS;
    return instructions.draft(name)?.text ?? instructions.files[name]?.text ?? "";
  },
  set: (text) => {
    if (template.value) template.value.text = text;
    else if (file.value) instructions.write(file.value, text);
  },
});
const isUnsaved = computed(() => !!file.value && !!instructions.draft(file.value));
const isUsed = computed(() => instructions.files[AGENTS]?.text === template.value?.text);

async function save(mayReplace = false) {
  isChanged.value = false;
  if (file.value && isUnsaved.value && !instructions.isBusy)
    isChanged.value = (await instructions.save(file.value, mayReplace)) === "changed";
}

function keepAsTemplate() {
  emit("show", instructions.makeTemplate(text.value, projects.project?.name ?? ""));
}

function remove() {
  isDeleting.value = false;
  if (template.value) instructions.removeTemplate(template.value.id);
  emit("close");
}

function handleKey(event: KeyboardEvent) {
  if (event.isComposing) return;
  if (event.key === "Escape") emit("close");
  else if (file.value && hasMainModifier(event) && ["s", "enter"].includes(event.key.toLowerCase())) void save();
  else return;
  event.preventDefault();
}

onMounted(() => (template.value && !template.value.name ? name : field).value?.focus());
// A new one that got nothing leaves nothing.
onBeforeUnmount(() => {
  const { value } = template;
  if (value && !value.name.trim() && !value.text.trim()) instructions.removeTemplate(value.id);
});
</script>

<template>
  <section class="page" :aria-label="file ?? 'Template'" @keydown="handleKey">
    <IconButton small class="back" :icon="ArrowLeft" label="Back to the instructions" @click="emit('close')" />
    <input
      v-if="template"
      ref="name"
      v-model="template.name"
      class="name"
      type="text"
      maxlength="64"
      placeholder="Name of the template"
      aria-label="Name of the template"
      autocomplete="off"
      spellcheck="false"
      @keydown.enter.prevent="field?.focus()"
    />
    <h2 v-else class="name">{{ file }}</h2>
    <textarea
      ref="field"
      v-model="text"
      class="text"
      placeholder="What should every agent know? What the project is, its commands, its rules."
      aria-label="Instructions"
      spellcheck="false"
    />
    <p v-if="instructions.problem" class="problem" role="alert">{{ instructions.problem }}</p>
    <footer class="footer">
      <template v-if="template">
        <span class="hint">Kept in the app for all your projects. A project gets a copy of its own.</span>
        <Button @click="isDeleting = true">Delete</Button>
        <Button
          v-if="projects.openPath"
          variant="primary"
          :disabled="isUsed || !text.trim() || instructions.isBusy"
          @click="instructions.use(template)"
        >
          {{ isUsed ? "In this project" : `Use in ${projects.project?.name ?? "project"}` }}
        </Button>
      </template>
      <template v-else>
        <span class="hint">{{ isUnsaved ? "Not saved yet." : "" }}</span>
        <Button v-if="isUnsaved" :disabled="instructions.isBusy" @click="file && instructions.discard(file)"
          >Discard</Button
        >
        <Button :disabled="!text.trim()" @click="keepAsTemplate">Keep as template</Button>
        <Button variant="primary" :disabled="!isUnsaved || instructions.isBusy" @click="save()">Save</Button>
      </template>
    </footer>
    <ConfirmDialog
      v-if="isDeleting"
      title="Delete this template?"
      confirm-label="Delete"
      is-danger
      @confirm="remove"
      @cancel="isDeleting = false"
    >
      <strong>{{ template?.name || "Untitled template" }}</strong> goes. Projects that use it keep their files.
    </ConfirmDialog>
    <ConfirmDialog
      v-if="isChanged"
      title="Save over the newer version?"
      confirm-label="Save over it"
      is-danger
      @confirm="save(true)"
      @cancel="isChanged = false"
    >
      <strong>{{ file }}</strong> was changed outside this page after you began to write. Those changes would be lost.
    </ConfirmDialog>
  </section>
</template>

<style scoped>
.page {
  display: flex;
  flex-direction: column;
  gap: var(--space-4);
  max-width: calc(var(--composer-width) + 2 * var(--space-3));
  height: 100%;
  margin-inline: auto;
  padding: var(--space-4) var(--space-6) calc(var(--bottom-bar-clearance) - var(--space-1));
  font-size: var(--text-small);
}

.back {
  flex: none;
  margin-left: -7px;
}

/* The caret shows where the focus is. */
.name,
.text {
  width: 100%;
  margin: 0;
  padding: 0;
  border: 0;
  outline: none;
  background: none;
  color: var(--text-primary);
  font: inherit;
  resize: none;
}

.name {
  flex: none;
  font-size: var(--text-title);
  font-weight: 600;
  letter-spacing: -0.02em;
}

.text {
  flex: 1;
  min-height: 0;
  color: var(--text-secondary);
  font-size: 14px;
  line-height: 1.6;
}

:is(.name, .text)::placeholder {
  color: var(--text-tertiary);
}

.problem {
  margin: 0;
  color: var(--text-danger);
}

.footer {
  display: flex;
  flex: none;
  align-items: center;
  gap: var(--space-2);
}

.hint {
  flex: 1;
  color: var(--text-tertiary);
  font-size: 12px;
}
</style>
