<script setup lang="ts">
import { computed, onMounted, shallowRef, useId, useTemplateRef, watch } from "vue";
import { Check, CheckCircle, Magnifier } from "reicon-vue";
import { hasMainModifier, isMac } from "../../../lib/platform";
import { inGroups } from "../../../ui/list-groups";
import { useProjectStore } from "../../project/project-store";
import { AGENTS, CLAUDE, useInstructionsStore, type FileName, type Template } from "./instructions-store";

const emit = defineEmits<{ show: [shown: FileName | Template] }>();

const projects = useProjectStore();
const instructions = useInstructionsStore();
const id = useId();
const field = useTemplateRef<HTMLInputElement>("field");
const list = useTemplateRef<HTMLElement>("list");
const query = shallowRef("");
const words = computed(() => query.value.trim().toLowerCase());

interface Row {
  key: string;
  group: string;
  name: string;
  line: string;
  shows: FileName | Template;
  /** A file of the project. */
  isOwn?: boolean;
  /** The file is there. */
  isThere?: boolean;
  isUnsaved?: boolean;
  /** What the button of the row does. */
  action?: { label: string; run: () => unknown };
  /** The project has just this text. */
  isUsed?: boolean;
}

/** The first words that are not a heading. */
const lineOf = (text: string) => {
  const lines = text.split("\n").map((line) => line.trim());
  return lines.find((line) => line && !line.startsWith("#")) ?? lines.find(Boolean) ?? "Empty";
};

const rows = computed<Row[]>(() => {
  const { files, isShared } = instructions;
  const agents = files[AGENTS];
  const claude = files[CLAUDE];
  const isLoaded = !!projects.openPath && instructions.loadedFor === projects.openPath;
  const own: Row[] = [];
  const add = (name: FileName, line: string, action?: Row["action"]) =>
    own.push({
      key: name,
      group: `In ${projects.project?.name ?? "this project"}`,
      name,
      line,
      shows: name,
      isOwn: true,
      isThere: !!files[name],
      isUnsaved: !!instructions.draft(name),
      action,
    });
  if (isLoaded) {
    if (agents || !claude) add(AGENTS, agents ? lineOf(agents.text) : "Not there yet. Write it, or use a template.");
    if (claude) {
      const share = { label: "Share with all agents", run: instructions.share };
      add(CLAUDE, isShared ? "Reads AGENTS.md" : lineOf(claude.text), agents || isShared ? undefined : share);
    } else if (agents)
      add(CLAUDE, "Not there, so Claude may miss AGENTS.md", { label: "Add", run: instructions.share });
  }
  const templates = instructions.templates.map((template): Row => {
    const isUsed = isLoaded && agents?.text === template.text;
    return {
      key: template.id,
      group: "Templates",
      name: template.name || "Untitled template",
      line: lineOf(template.text),
      shows: template,
      isUsed,
      action:
        isLoaded && !isUsed && template.text.trim()
          ? { label: "Use", run: () => instructions.use(template) }
          : undefined,
    };
  });
  return [...own, ...templates].filter(({ name, line }) => `${name} ${line}`.toLowerCase().includes(words.value));
});

const groups = computed(() => inGroups(rows.value));

const activeKey = shallowRef("");
const activeIndex = computed(() =>
  Math.max(
    0,
    rows.value.findIndex(({ key }) => key === activeKey.value),
  ),
);
const active = computed<Row | undefined>(() => rows.value[activeIndex.value]);

function handleKey(event: KeyboardEvent) {
  if (event.isComposing) return;
  const { length } = rows.value;
  const step = event.key === "ArrowDown" ? 1 : event.key === "ArrowUp" ? -1 : 0;
  const row = active.value;
  if (step !== 0 && length > 0) activeKey.value = rows.value[(activeIndex.value + step + length) % length].key;
  else if (event.key === "Enter" && row) {
    if (hasMainModifier(event) && row.action) row.action.run();
    else emit("show", row.shows);
  } else if (event.key === "Escape" && query.value) query.value = "";
  else return;
  event.preventDefault();
}

watch(words, () => (activeKey.value = ""));
watch(
  activeIndex,
  (index) => {
    // The first one also shows the name of its group.
    if (index === 0) list.value?.scrollTo({ top: 0 });
    else list.value?.querySelector("[aria-selected=true]")?.scrollIntoView({ block: "nearest" });
  },
  { flush: "post" },
);

const focus = () => field.value?.focus({ preventScroll: true });
defineExpose({ focus });
onMounted(focus);
</script>

<template>
  <section class="page" aria-label="Instructions">
    <div class="search">
      <Magnifier :size="16" aria-hidden="true" />
      <input
        ref="field"
        v-model="query"
        class="field"
        type="text"
        role="combobox"
        placeholder="Search instructions"
        aria-label="Search the instructions of the project and your templates"
        aria-expanded="true"
        :aria-controls="id"
        :aria-activedescendant="rows.length > 0 ? `${id}-${activeIndex}` : undefined"
        autocomplete="off"
        spellcheck="false"
        @keydown="handleKey"
      />
      <button type="button" class="new" @click="emit('show', instructions.makeTemplate())">New template</button>
    </div>

    <p v-if="instructions.problem" class="note problem" role="alert">{{ instructions.problem }}</p>

    <!-- Pressing the mouse here must not take the focus out of the search. -->
    <div :id="id" ref="list" class="list" role="listbox" aria-label="Instructions" @mousedown.prevent>
      <div v-for="group in groups" :key="group.title" role="group" :aria-label="group.title">
        <p class="heading-of" role="presentation">{{ group.title }}</p>
        <div :class="{ there: group.rows[0].row.isOwn }" role="presentation">
          <div
            v-for="{ row, index } in group.rows"
            :id="`${id}-${index}`"
            :key="row.key"
            class="entry"
            :class="{ active: index === activeIndex }"
            role="option"
            :aria-selected="index === activeIndex"
            @mousemove="activeKey = row.key"
            @click="emit('show', row.shows)"
          >
            <template v-if="row.isOwn">
              <CheckCircle v-if="row.isThere" class="there-mark" :size="14" aria-hidden="true" />
              <span v-else class="missing" />
            </template>
            <span class="name">{{ row.name }}</span>
            <span class="title line">{{ row.line }}</span>
            <span v-if="row.isUnsaved" class="age">Not saved</span>
            <span v-if="row.isUsed" class="is-there"><Check :size="12" aria-hidden="true" />In use</span>
            <button
              v-if="row.action"
              type="button"
              class="action"
              tabindex="-1"
              :disabled="instructions.isBusy"
              :aria-label="`${row.action.label}: ${row.name}`"
              @click.stop="row.action.run()"
            >
              {{ row.action.label }}
            </button>
          </div>
        </div>
      </div>
      <p v-if="rows.length === 0" class="note">
        {{ words ? `Nothing matches “${query.trim()}”.` : "No templates yet. Write one, and use it in every project." }}
      </p>
    </div>

    <footer class="footer">
      <span class="hint">
        {{
          projects.openPath
            ? "Agents read AGENTS.md first. CLAUDE.md points Claude to it."
            : "Open a project to use a template in it."
        }}
      </span>
      <span class="keys" aria-hidden="true">
        <span><kbd>↑</kbd><kbd>↓</kbd> Choose</span>
        <span><kbd>↵</kbd> Open</span>
        <span v-if="active?.action"
          ><kbd>{{ isMac ? "⌘↵" : "Ctrl ↵" }}</kbd> {{ active.action.label }}</span
        >
      </span>
    </footer>
  </section>
</template>

<style scoped src="../../../ui/list-page.css"></style>
<style scoped src="../../../ui/list-groups.css"></style>
<style scoped>
.page {
  padding-top: var(--space-3);
}

.new,
.action {
  flex: none;
  height: 26px;
  padding-inline: 10px;
  border: 0;
  border-radius: var(--radius-medium);
  background: var(--bg-hover);
  color: var(--text-primary);
  font: inherit;
  font-size: 12px;
  transition:
    background-color var(--duration-fast) var(--ease-out),
    color var(--duration-fast) var(--ease-out);
}

.new {
  color: var(--text-secondary);
}

:is(.new, .action):hover {
  background: var(--bg-selected);
  color: var(--text-primary);
}

.action:disabled {
  color: var(--text-tertiary);
  pointer-events: none;
}

/* An empty ring where the check of a file is. */
.missing {
  flex: none;
  width: 12px;
  height: 12px;
  margin-inline: 1px;
  border: 1.5px dashed var(--border-strong);
  border-radius: 50%;
}

.name {
  flex: none;
  max-width: 50%;
  overflow: hidden;
  color: var(--text-primary);
  text-overflow: ellipsis;
  white-space: nowrap;
}

.line {
  color: var(--text-tertiary);
}
</style>
