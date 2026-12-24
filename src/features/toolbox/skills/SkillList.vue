<script setup lang="ts">
import { computed, onMounted, shallowRef, useId, useTemplateRef, watch } from "vue";
import { Magnifier, Star } from "reicon-vue";
import { hasMainModifier, isMac, shortcutLabel } from "../../../lib/platform";
import { tokenCount } from "../../../lib/token-count";
import { useProjectStore } from "../../project/project-store";
import { skillsApi, type ListedSkill, type ProjectSkill, type SkillId } from "./skills-api";
import { isSame, textOf, useSkillsStore } from "./skills-store";

const emit = defineEmits<{
  show: [skill: ProjectSkill | (SkillId & { name: string; installs?: number })];
  write: [];
}>();

const projects = useProjectStore();
const skills = useSkillsStore();
const id = useId();
const field = useTemplateRef<HTMLInputElement>("field");
const list = useTemplateRef<HTMLElement>("list");
const query = shallowRef("");
const words = computed(() => query.value.trim().toLowerCase());

const found = shallowRef<ListedSkill[]>([]);
/** The words that `found` is for. */
const foundFor = shallowRef("");
const searchProblem = shallowRef("");
/** The site refuses less. */
const SHORTEST = 2;
/** Until the user stops writing. */
const PAUSE = 200;

watch(words, (wanted, _, onCleanup) => {
  // An answer that comes after the next question is for nobody.
  let isOld = false;
  searchProblem.value = "";
  const timer = setTimeout(async () => {
    try {
      const answer = await skillsApi.search(wanted);
      if (!isOld) found.value = answer;
    } catch (reason) {
      if (!isOld) [found.value, searchProblem.value] = [[], textOf(reason)];
    }
    if (!isOld) foundFor.value = wanted;
  }, PAUSE);
  onCleanup(() => {
    isOld = true;
    clearTimeout(timer);
  });
  if (wanted.length < SHORTEST) clearTimeout(timer);
});
const isSearching = computed(() => words.value.length >= SHORTEST && foundFor.value !== words.value);

interface Row {
  key: string;
  group: string;
  name: string;
  line: string;
  installs?: number;
  /** In the project. */
  own?: ProjectSkill;
  /** On GitHub, so it can be a favorite. */
  origin?: SkillId & { name: string };
  /** What the button of the row does. Three dots when its page comes first. */
  action?: "Add" | "Add…" | "Update…";
}

const rows = computed<Row[]>(() => {
  const matches = (...texts: string[]) => texts.join(" ").toLowerCase().includes(words.value);
  const own = skills.inProject
    .filter(({ name, description, source }) => matches(name, description, source ?? ""))
    .map((skill): Row => {
      const { name, source, skillId } = skill;
      return {
        key: skill.places[0],
        group: "In this project",
        name,
        line: skill.description,
        own: skill,
        origin: source ? { source, skillId, name } : undefined,
        action: skills.hasUpdate(skill) ? "Update…" : undefined,
      };
    });
  const canAdd = !!projects.openPath;
  const listed = (group: string, all: readonly (SkillId & { name: string; installs?: number })[]) =>
    all
      .filter((skill) => !skills.installed(skill))
      .map((skill): Row => {
        const isSeen = group === "Favorites" && !!skills.favorite(skill)?.hash;
        return {
          key: `${skill.source}/${skill.skillId}`,
          group,
          name: skill.name,
          line: skill.source,
          installs: skill.installs,
          origin: skill,
          action: canAdd ? (isSeen ? "Add" : "Add…") : undefined,
        };
      });
  const others = words.value ? (words.value.length < SHORTEST ? [] : found.value) : (skills.popular ?? []);
  return [
    ...own,
    ...listed(
      "Favorites",
      skills.favorites.filter(({ name, source }) => matches(name, source)),
    ),
    ...listed(
      words.value ? "On skills.sh" : "Popular on skills.sh",
      others.filter((skill) => !skills.favorites.some((favorite) => isSame(favorite, skill))),
    ),
  ];
});

/** A key and not a position, because answers that come later add rows. */
const activeKey = shallowRef("");
const activeIndex = computed(() =>
  Math.max(
    0,
    rows.value.findIndex(({ key }) => key === activeKey.value),
  ),
);
const active = computed<Row | undefined>(() => rows.value[activeIndex.value]);

const show = ({ own, origin, installs }: Row) => {
  if (own) emit("show", own);
  else if (origin) emit("show", { ...origin, installs });
};

async function act(row: Row) {
  if (!row.origin || !row.action || skills.busy) return;
  if (row.action === "Add") {
    const favorite = skills.favorite(row.origin);
    if (favorite && (await skills.addSeen(favorite))) return;
  }
  emit("show", { ...row.origin, installs: row.installs });
}

function handleKey(event: KeyboardEvent) {
  if (event.isComposing) return;
  const { length } = rows.value;
  const step = event.key === "ArrowDown" ? 1 : event.key === "ArrowUp" ? -1 : 0;
  const row = active.value;
  if (step !== 0 && length > 0) activeKey.value = rows.value[(activeIndex.value + step + length) % length].key;
  else if (event.key === "Enter" && row) void (hasMainModifier(event) && row.action ? act(row) : show(row));
  else if (event.key.toLowerCase() === "d" && hasMainModifier(event) && row?.origin) skills.toggleFavorite(row.origin);
  else if (event.key === "Escape" && query.value) query.value = "";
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
  <section class="page" aria-label="Skills">
    <div class="search">
      <Magnifier :size="16" aria-hidden="true" />
      <input
        ref="field"
        v-model="query"
        class="field"
        type="text"
        role="combobox"
        placeholder="Search skills"
        aria-label="Search the skills of the project, your favorites and skills.sh"
        aria-expanded="true"
        :aria-controls="id"
        :aria-activedescendant="rows.length > 0 ? `${id}-${activeIndex}` : undefined"
        autocomplete="off"
        spellcheck="false"
        @keydown="handleKey"
      />
      <button v-if="projects.openPath" type="button" class="write" @click="emit('write')">Write a skill</button>
    </div>

    <p v-if="skills.problem" class="note problem" role="alert">{{ skills.problem }}</p>

    <!-- Pressing the mouse here must not take the focus out of the search. -->
    <div :id="id" ref="list" class="list" role="listbox" aria-label="Skills" @mousedown.prevent>
      <template v-for="(row, i) in rows" :key="row.key">
        <p v-if="row.group !== rows[i - 1]?.group" class="group" role="presentation">
          {{ row.group }}
          <span
            v-if="row.own && !words && skills.cost.skills > 0"
            title="Agents always read the names and the descriptions. Estimated with 4 characters for each token."
          >
            about {{ tokenCount(skills.cost.tokens) }} tokens in every chat (estimate)
          </span>
        </p>
        <div
          :id="`${id}-${i}`"
          class="entry"
          :class="{ active: i === activeIndex }"
          role="option"
          :aria-selected="i === activeIndex"
          @mousemove="activeKey = row.key"
          @click="show(row)"
        >
          <span class="name">{{ row.name }}</span>
          <span class="title line" :title="row.line">{{ row.line }}</span>
          <span v-if="row.own?.isEdited" class="age">Edited</span>
          <button
            v-if="row.action && (i === activeIndex || row.own || skills.busy === row.origin?.skillId)"
            type="button"
            class="action"
            :class="{ update: row.own }"
            tabindex="-1"
            :disabled="!!skills.busy"
            :aria-label="`${row.action} ${row.name}`"
            @click.stop="act(row)"
          >
            {{ skills.busy === row.origin?.skillId ? "Adding…" : row.action }}
          </button>
          <span v-if="row.installs" class="age" :title="`${row.installs.toLocaleString('en')} installs`">
            {{ tokenCount(row.installs) }}
          </span>
          <button
            v-if="row.origin"
            type="button"
            class="star"
            :class="{ starred: skills.favorite(row.origin) }"
            tabindex="-1"
            :aria-label="`Favorite ${row.name}`"
            :aria-pressed="!!skills.favorite(row.origin)"
            :title="`Favorite (${shortcutLabel('D')})`"
            @click.stop="skills.toggleFavorite(row.origin)"
          >
            <Star :size="14" :weight="skills.favorite(row.origin) ? 'Filled' : 'Outline'" aria-hidden="true" />
          </button>
          <span v-else class="star" />
        </div>
      </template>

      <p v-if="isSearching" class="note" role="status">Searching skills.sh…</p>
      <p v-else-if="words && (searchProblem || rows.length === 0)" class="note">
        {{ searchProblem || `No skill matches “${query.trim()}”.` }}
      </p>
      <p v-else-if="!words && skills.offline" class="note">{{ skills.offline }}</p>
      <p v-else-if="!words && !skills.popular" class="note" role="status">Loading what is popular…</p>
    </div>

    <footer class="footer">
      <span class="hint">
        {{
          projects.openPath
            ? "Anyone can publish on skills.sh, so look first."
            : "Open a project to add skills to it."
        }}
      </span>
      <span class="keys" aria-hidden="true">
        <span><kbd>↑</kbd><kbd>↓</kbd> Choose</span>
        <span><kbd>↵</kbd> Open</span>
        <span v-if="active?.action === 'Add'"
          ><kbd>{{ isMac ? "⌘↵" : "Ctrl ↵" }}</kbd> Add</span
        >
        <span v-if="active?.origin"
          ><kbd>{{ shortcutLabel("D") }}</kbd> Favorite</span
        >
      </span>
    </footer>
  </section>
</template>

<style scoped src="../../../ui/list-page.css"></style>
<style scoped>
.page {
  padding-top: var(--space-3);
}

.write,
.action,
.star {
  flex: none;
  border: 0;
  background: none;
  color: var(--text-secondary);
  font: inherit;
  font-size: 12px;
  transition:
    background-color var(--duration-fast) var(--ease-out),
    color var(--duration-fast) var(--ease-out);
}

.write,
.action {
  height: 26px;
  padding-inline: 10px;
  border-radius: var(--radius-medium);
}

.write {
  background: var(--bg-hover);
}

:is(.write, .action):hover {
  background: var(--bg-selected);
  color: var(--text-primary);
}

.action {
  color: var(--text-primary);
}

.update {
  color: var(--accent-text);
}

.action:disabled {
  color: var(--text-tertiary);
  pointer-events: none;
}

.group {
  display: flex;
  justify-content: space-between;
  gap: var(--space-4);
  margin: 0;
  padding: var(--space-4) var(--space-3) var(--space-1);
  color: var(--text-tertiary);
  font-size: 12px;
}

.group:first-child {
  padding-top: var(--space-2);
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

.star {
  display: grid;
  place-items: center;
  width: 24px;
  height: 24px;
  margin-right: -5px;
  padding: 0;
  color: var(--text-tertiary);
}

/* Only the row in use and the favorites have one, so that the list stays quiet. */
.entry:not(.active) .star:not(.starred) {
  visibility: hidden;
}

.star:hover {
  color: var(--text-primary);
}

.starred,
.starred:hover {
  color: var(--accent-text);
}
</style>
