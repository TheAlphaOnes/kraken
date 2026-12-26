<script setup lang="ts">
import { computed, onBeforeUnmount, onMounted, shallowRef, useId, useTemplateRef, watch } from "vue";
import { ArrowLeft, Check, Magnifier } from "reicon-vue";
import Button from "../../../ui/Button.vue";
import IconButton from "../../../ui/IconButton.vue";
import { useProjectStore } from "../../project/project-store";
import { SHORTEST, useSkillSearch } from "./skill-search";
import type { SkillId } from "./skills-api";
import { isSame, useSkillsStore, type Profile } from "./skills-store";

/** The name and the skills of a profile. Each change is kept at once. */
const { profile } = defineProps<{ profile: Profile }>();
const emit = defineEmits<{ close: []; remove: [] }>();

type Skill = SkillId & { name: string };

const projects = useProjectStore();
const skills = useSkillsStore();
const id = useId();
const name = useTemplateRef<HTMLInputElement>("name");
const field = useTemplateRef<HTMLInputElement>("field");
const list = useTemplateRef<HTMLElement>("list");
const query = shallowRef("");
const words = computed(() => query.value.trim().toLowerCase());
const { found, searchProblem, isSearching } = useSkillSearch(words);

const isIn = (skill: Skill, all: readonly Skill[]) => all.some((one) => isSame(one, skill));
const missing = computed(() => skills.missing(profile).length);
const isBusy = computed(() => skills.busy === profile.id);

/** What it had when the page opened. A row stays in its place when the user takes the skill out or puts it in. */
const before = profile.skills.map((skill) => ({ ...skill }));

const rows = computed(() => {
  const ofProject = skills.inProject.flatMap(({ source, skillId, name }) =>
    source ? [{ source, skillId, name }] : [],
  );
  const online: Skill[] = words.value.length >= SHORTEST ? found.value : words.value ? [] : (skills.popular ?? []);
  const offered = [...ofProject, ...skills.favorites, ...online];
  const groups: [string, readonly Skill[]][] = [
    ["In this profile", [...before, ...profile.skills.filter((skill) => !isIn(skill, [...before, ...offered]))]],
    ["In this project", ofProject],
    ["Favorites", skills.favorites],
    [words.value ? "On skills.sh" : "Popular on skills.sh", online],
  ];
  const shown: (Skill & { group: string; key: string })[] = [];
  for (const [group, all] of groups)
    for (const skill of all) {
      // The site finds more than what has the words in its name.
      const matches = all === online || `${skill.name} ${skill.source}`.toLowerCase().includes(words.value);
      if (matches && !isIn(skill, shown)) shown.push({ ...skill, group, key: `${skill.source}/${skill.skillId}` });
    }
  return shown;
});

const activeKey = shallowRef("");
const activeIndex = computed(() =>
  Math.max(
    0,
    rows.value.findIndex(({ key }) => key === activeKey.value),
  ),
);
watch(words, () => (activeKey.value = ""));
watch(
  activeIndex,
  (index) => {
    if (index === 0) list.value?.scrollTo({ top: 0 });
    else list.value?.querySelector("[data-active=true]")?.scrollIntoView({ block: "nearest" });
  },
  { flush: "post" },
);

function handleKey(event: KeyboardEvent) {
  if (event.isComposing) return;
  const { length } = rows.value;
  const step = event.key === "ArrowDown" ? 1 : event.key === "ArrowUp" ? -1 : 0;
  const row = rows.value[activeIndex.value];
  if (step !== 0 && length > 0) activeKey.value = rows.value[(activeIndex.value + step + length) % length].key;
  else if (event.key === "Enter" && row) skills.toggleInProfile(profile, row);
  else if (event.key === "Escape" && query.value) query.value = "";
  else return;
  event.preventDefault();
  event.stopPropagation();
}

// A new one that got nothing leaves nothing.
onBeforeUnmount(() => {
  if (!profile.name.trim() && profile.skills.length === 0) skills.removeProfile(profile.id);
});
onMounted(() => (profile.name ? field : name).value?.focus());
</script>

<template>
  <section class="page" aria-label="Profile" @keydown.esc="emit('close')">
    <header class="head">
      <IconButton small :icon="ArrowLeft" label="Back to the skills" @click="emit('close')" />
      <input
        ref="name"
        v-model="profile.name"
        class="heading"
        type="text"
        maxlength="64"
        placeholder="Name of the profile"
        aria-label="Name of the profile"
        autocomplete="off"
        spellcheck="false"
        @keydown.enter.prevent="field?.focus()"
      />
      <Button @click="emit('remove')">Delete</Button>
      <Button
        v-if="projects.openPath"
        variant="primary"
        :disabled="missing === 0 || !!skills.busy"
        @click="skills.addProfile(profile)"
      >
        <template v-if="isBusy && skills.progress"
          >Adding {{ skills.progress.done + 1 }} of {{ skills.progress.total }}…</template
        >
        <template v-else-if="profile.skills.length > 0 && missing === 0">All in this project</template>
        <template v-else>Add all to {{ projects.project?.name ?? "project" }}</template>
      </Button>
    </header>

    <div class="search">
      <Magnifier :size="16" aria-hidden="true" />
      <input
        ref="field"
        v-model="query"
        class="field"
        type="text"
        role="combobox"
        placeholder="Search skills to put in"
        aria-label="Search skills to put in this profile"
        aria-expanded="true"
        :aria-controls="id"
        :aria-activedescendant="rows.length > 0 ? `${id}-${activeIndex}` : undefined"
        autocomplete="off"
        spellcheck="false"
        @keydown="handleKey"
      />
    </div>

    <p v-if="skills.problem" class="note problem" role="alert">{{ skills.problem }}</p>

    <!-- Pressing the mouse here must not take the focus out of the search. -->
    <div
      :id="id"
      ref="list"
      class="list"
      role="listbox"
      aria-label="Skills"
      aria-multiselectable="true"
      @mousedown.prevent
    >
      <template v-for="(row, i) in rows" :key="row.key">
        <p v-if="row.group !== rows[i - 1]?.group" class="group" role="presentation">{{ row.group }}</p>
        <div
          :id="`${id}-${i}`"
          class="entry"
          :class="{ active: i === activeIndex }"
          role="option"
          :data-active="i === activeIndex"
          :aria-selected="isIn(row, profile.skills)"
          @mousemove="activeKey = row.key"
          @click="skills.toggleInProfile(profile, row)"
        >
          <span class="mark"><Check v-if="isIn(row, profile.skills)" :size="14" aria-hidden="true" /></span>
          <span class="name">{{ row.name }}</span>
          <span class="title line">{{ row.source }}</span>
        </div>
      </template>
      <p v-if="isSearching" class="note" role="status">Searching skills.sh…</p>
      <p v-else-if="searchProblem || rows.length === 0" class="note">
        {{ searchProblem || (words ? `No skill matches “${query.trim()}”.` : "Search for a skill to put in.") }}
      </p>
    </div>

    <footer class="footer">
      <span class="hint">{{ profile.skills.length === 1 ? "1 skill" : `${profile.skills.length} skills` }}</span>
      <span class="keys" aria-hidden="true">
        <span><kbd>↑</kbd><kbd>↓</kbd> Choose</span>
        <span><kbd>↵</kbd> Put in or take out</span>
        <span><kbd>esc</kbd> Back</span>
      </span>
    </footer>
  </section>
</template>

<style scoped src="../../../ui/list-page.css"></style>
<style scoped>
.page {
  padding-top: var(--space-3);
}

.head {
  display: flex;
  flex: none;
  align-items: center;
  gap: var(--space-2);
  padding: var(--space-1) var(--space-3) var(--space-1) var(--space-1);
}

/* The caret shows where the focus is. */
.heading {
  flex: 1;
  min-width: 0;
  padding: 0;
  border: 0;
  outline: none;
  background: none;
  color: var(--text-primary);
  font: inherit;
  font-size: var(--text-title);
  font-weight: 600;
  letter-spacing: -0.02em;
}

.heading::placeholder {
  color: var(--text-tertiary);
}

.group {
  margin: 0;
  padding: var(--space-4) var(--space-3) var(--space-1);
  color: var(--text-tertiary);
  font-size: 12px;
}

.group:first-child {
  padding-top: var(--space-2);
}

.mark {
  display: grid;
  flex: none;
  place-items: center;
  width: 16px;
  color: var(--accent-text);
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
