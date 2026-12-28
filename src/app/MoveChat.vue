<script setup lang="ts">
import { computed, onMounted, reactive, shallowRef, useId, useTemplateRef, watch } from "vue";
import { Brush, ChatRoundLine, Folder, Magnifier, Note } from "reicon-vue";
import { useChatsStore, type Chat } from "../features/chat/chats-store";
import { useDrawingsStore } from "../features/diagrams/drawings-store";
import { baseName, useProjectStore } from "../features/project/project-store";
import CheckBox from "../ui/CheckBox.vue";

/** Takes a chat to another project, with the drawings and the notes that the user wants there. */
const { chat } = defineProps<{ chat: Chat }>();
const emit = defineEmits<{ close: []; moved: [project: string] }>();

const chats = useChatsStore();
const drawings = useDrawingsStore();
const projects = useProjectStore();
const id = useId();
const field = useTemplateRef<HTMLInputElement>("field");
const list = useTemplateRef<HTMLElement>("list");
const query = shallowRef("");
const problem = shallowRef("");
const isMoving = shallowRef(false);
const hasNotes = shallowRef(false);
const loadNotes = () => import("../features/scratchpad/notes");

/** The keys of what comes along. */
const chosen = reactive(new Set<string>());
const NOTES = "notes";

interface Item {
  key: string;
  label: string;
  note?: string;
  icon: typeof Folder;
  group: "Take along" | "Move to";
  title?: string;
  run: () => void;
}

const toggle = (key: string) => void (chosen.delete(key) || chosen.add(key));

const items = computed<Item[]>(() => [
  ...drawings.drawings.map(({ id, name }) => ({
    key: id,
    label: name,
    note: "Drawing",
    icon: Brush,
    group: "Take along" as const,
    run: () => toggle(id),
  })),
  ...(hasNotes.value
    ? [
        {
          key: NOTES,
          label: "Scratchpad",
          note: "A copy, below the notes there",
          icon: Note,
          group: "Take along" as const,
          run: () => toggle(NOTES),
        },
      ]
    : []),
  ...projects.places
    .filter(({ path, isMissing }) => !isMissing && path !== chat.project)
    .map(({ name, path, isHome }) => ({
      key: path,
      label: name,
      icon: isHome ? ChatRoundLine : Folder,
      group: "Move to" as const,
      title: path,
      run: () => void move(path),
    })),
]);
const shown = computed(() => {
  const wanted = query.value.trim().toLowerCase();
  return items.value.filter(({ label }) => label.toLowerCase().includes(wanted));
});

/** Null is the first project, because what comes along is already chosen. */
const activeKey = shallowRef<string | null>(null);
const activeIndex = computed(() => {
  const known = shown.value.findIndex(({ key }) => key === activeKey.value);
  return known >= 0
    ? known
    : Math.max(
        0,
        shown.value.findIndex(({ group }) => group === "Move to"),
      );
});

async function move(project: string) {
  if (isMoving.value) return;
  isMoving.value = true;
  problem.value = "";
  const from = chat.project;
  const along = drawings.drawings.filter(({ id }) => chosen.has(id)).map(({ id }) => id);
  let hasMoved = false;
  try {
    await chats.moveToProject(chat.id, project);
    hasMoved = true;
    await drawings.moveToProject(along, project);
    if (chosen.has(NOTES)) await (await loadNotes()).copyNotes(from, project);
    emit("moved", project);
  } catch (reason) {
    const why = reason instanceof Error ? reason.message : String(reason);
    const what = hasMoved ? "The chat moved, but not everything came along." : "The chat stays where it is.";
    problem.value = `${what} ${why}`;
    if (!hasMoved) return;
    chats.error = problem.value;
    emit("moved", project);
  } finally {
    isMoving.value = false;
  }
}

function handleKey(event: KeyboardEvent) {
  if (event.isComposing) return;
  const { length } = shown.value;
  const step = event.key === "ArrowDown" ? 1 : event.key === "ArrowUp" ? -1 : 0;
  if (step !== 0 && length > 0) activeKey.value = shown.value[(activeIndex.value + step + length) % length].key;
  else if (event.key === "Enter" && length > 0) {
    // So that the row stays marked when it is the first one that was.
    activeKey.value = shown.value[activeIndex.value].key;
    shown.value[activeIndex.value].run();
  } else if (event.key === "Escape" && query.value) query.value = "";
  else if (event.key === "Escape") emit("close");
  else return;
  event.preventDefault();
}

watch(query, () => (activeKey.value = null));
watch(activeIndex, () => list.value?.querySelector("[aria-selected=true]")?.scrollIntoView({ block: "nearest" }), {
  flush: "post",
});

/** Those that the agent of this chat drew or read. Their file is in what it said or did. */
function chooseOwn() {
  const files = new Map(
    drawings.drawings.map((drawing) => [drawing.id, JSON.stringify(drawings.pathOf(drawing)).slice(1, -1)]),
  );
  for (const message of chat.messages) {
    if (files.size === 0) return;
    const text = JSON.stringify(message);
    for (const [id, file] of files) if (text.includes(file)) (chosen.add(id), files.delete(id));
  }
}

onMounted(async () => {
  field.value?.focus({ preventScroll: true });
  try {
    await drawings.load();
    // Right before they are looked at, because a chat that is not in front can give them back.
    await chats.loadMessages(chat);
    chooseOwn();
    hasNotes.value = await (await loadNotes()).hasNotes(chat.project);
  } catch (reason) {
    problem.value = `Could not tell what belongs to this chat. ${reason instanceof Error ? reason.message : String(reason)}`;
  }
});
</script>

<template>
  <section class="page" aria-label="Move a chat" :aria-busy="isMoving">
    <label class="search">
      <Magnifier :size="16" aria-hidden="true" />
      <input
        ref="field"
        v-model="query"
        class="field"
        type="text"
        role="combobox"
        :placeholder="`Move ${chat.title} to…`"
        aria-label="Search projects and drawings"
        aria-expanded="true"
        :aria-controls="id"
        :aria-activedescendant="shown.length > 0 ? `${id}-${activeIndex}` : undefined"
        autocomplete="off"
        spellcheck="false"
        @keydown="handleKey"
      />
    </label>

    <p v-if="problem" class="note problem" role="alert">{{ problem }}</p>

    <!-- Pressing the mouse here must not take the focus out of the search. -->
    <div :id="id" ref="list" class="list" role="listbox" aria-label="Projects and drawings" @mousedown.prevent>
      <template v-for="({ key, label, note, icon, group, title, run }, i) in shown" :key="key">
        <p v-if="group !== shown[i - 1]?.group" class="group" role="presentation">{{ group }}</p>
        <div
          :id="`${id}-${i}`"
          class="entry"
          :class="{ active: i === activeIndex }"
          role="option"
          :aria-selected="i === activeIndex"
          :aria-checked="group === 'Take along' ? chosen.has(key) : undefined"
          :title="title"
          @mousemove="activeKey = key"
          @click="run"
        >
          <component :is="icon" class="icon" :size="16" aria-hidden="true" />
          <span class="title">{{ label }}</span>
          <span v-if="note" class="age">{{ note }}</span>
          <CheckBox
            v-if="group === 'Take along'"
            class="check"
            :on="chosen.has(key)"
            tabindex="-1"
            aria-hidden="true"
          />
        </div>
      </template>
      <p v-if="shown.length === 0" class="note">
        {{ query.trim() ? `Nothing matches “${query.trim()}”.` : "There is no other project. Add one first." }}
      </p>
    </div>

    <footer class="footer">
      <span class="hint" role="status">{{
        isMoving
          ? "Moving…"
          : chat.worktree
            ? `Its worktree stays in ${baseName(chat.project)}.`
            : "Files of the project stay where they are."
      }}</span>
      <span v-if="shown.length > 0" class="keys" aria-hidden="true">
        <span><kbd>↵</kbd> {{ shown[activeIndex].group === "Move to" ? "Move" : "Choose" }}</span>
      </span>
      <button type="button" class="back" @click="emit('close')"><kbd>esc</kbd> Back</button>
    </footer>
  </section>
</template>

<style scoped src="../ui/list-page.css"></style>
<style scoped>
.group {
  margin: 0;
  padding: var(--space-4) var(--space-3) var(--space-1);
  color: var(--text-tertiary);
  font-size: 12px;
}

.group:first-child {
  padding-top: var(--space-2);
}

.icon,
.age {
  flex: none;
}

/* The whole row is pressed. */
.check {
  pointer-events: none;
}
</style>
