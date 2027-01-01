<script setup lang="ts">
import { computed, nextTick, onMounted, shallowReactive, shallowRef, useId, useTemplateRef, watch } from "vue";
import { Check, CheckCircle, Layers, Magnifier, Star, Trash2 } from "reicon-vue";
import { hasMainModifier, isMac, shortcutLabel } from "../../../lib/platform";
import { tokenCount } from "../../../lib/token-count";
import IconButton from "../../../ui/IconButton.vue";
import NameTile from "../../../ui/NameTile.vue";
import RowSkeleton from "../../../ui/RowSkeleton.vue";
import { inGroups } from "../../../ui/list-groups";
import { useProjectStore } from "../../project/project-store";
import { SHORTEST, useSkillSearch } from "./skill-search";
import type { ProjectSkill, SkillId } from "./skills-api";
import { isSame, keyOf, useSkillsStore, type Profile } from "./skills-store";

const emit = defineEmits<{
  show: [skill: ProjectSkill | (SkillId & { name: string; installs?: number })];
  write: [];
  profile: [profile: Profile];
  remove: [skill: ProjectSkill];
}>();

/** More of the project hide what can be added. */
const FEW = 6;

const projects = useProjectStore();
const skills = useSkillsStore();
const id = useId();
const field = useTemplateRef<HTMLInputElement>("field");
const list = useTemplateRef<HTMLElement>("list");
const query = shallowRef("");
const words = computed(() => query.value.trim().toLowerCase());

const showsAll = shallowRef(false);
/** Added here just now. Their rows stay in place, and say so. */
const added = shallowReactive(new Set<string>());

const { found, searchProblem, isSearching } = useSkillSearch(words);

interface Row {
  key: string;
  group: string;
  name: string;
  line: string;
  installs?: number;
  /** In the project. */
  own?: ProjectSkill;
  profile?: Profile;
  /** On GitHub, so it can be a favorite. */
  origin?: SkillId & { name: string };
  isAdded?: boolean;
  /** What the button of the row does. */
  action?: "Add" | "Update" | "Add all";
}

/** Only without a search, which has to find all. */
const hidesSome = computed(() => !words.value && !showsAll.value && skills.inProject.length > FEW + 1);
const here = computed(() => `In ${projects.project?.name ?? "this project"}`);

const rows = computed<Row[]>(() => {
  const matches = (...texts: string[]) => texts.join(" ").toLowerCase().includes(words.value);
  const inProject = skills.inProject
    .filter(({ name, description, source }) => matches(name, description, source ?? ""))
    .map((skill): Row => {
      const { name, source, skillId } = skill;
      return {
        key: skill.places[0],
        group: here.value,
        name,
        line: skill.description,
        own: skill,
        origin: source ? { source, skillId, name } : undefined,
        action: skills.hasUpdate(skill) ? "Update" : undefined,
      };
    });
  const own = hidesSome.value
    ? inProject.sort((a, b) => Number(!!b.action) - Number(!!a.action)).slice(0, FEW)
    : inProject;
  const canAdd = !!projects.openPath;
  const profiles = skills.profiles
    .filter(({ name, skills }) => matches(name, ...skills.map(({ name }) => name)))
    .map((profile): Row => ({
      key: profile.id,
      group: "Profiles",
      name: profile.name || "Untitled profile",
      line: profile.skills.map(({ name }) => name).join(", ") || "No skills yet",
      profile,
      isAdded: canAdd && profile.skills.length > 0 && skills.missing(profile).length === 0,
      action: canAdd && skills.missing(profile).length > 0 ? "Add all" : undefined,
    }));
  const listed = (group: string, all: readonly (SkillId & { name: string; installs?: number })[]) =>
    all
      .filter((skill) => !skills.installed(skill) || added.has(keyOf(skill)))
      .map((skill): Row => ({
        key: keyOf(skill),
        group,
        name: skill.name,
        line: skill.source,
        installs: skill.installs,
        origin: skill,
        isAdded: !!skills.installed(skill),
        action: canAdd && !skills.installed(skill) ? "Add" : undefined,
      }));
  const others = words.value ? (words.value.length < SHORTEST ? [] : found.value) : (skills.popular ?? []);
  return [
    ...own,
    ...profiles,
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

const groups = computed(() => inGroups(rows.value));

/** A key and not a position, because answers that come later add rows. */
const activeKey = shallowRef("");
const activeIndex = computed(() =>
  Math.max(
    0,
    rows.value.findIndex(({ key }) => key === activeKey.value),
  ),
);
const active = computed<Row | undefined>(() => rows.value[activeIndex.value]);

const show = ({ own, origin, installs, profile }: Row) => {
  if (profile) emit("profile", profile);
  else if (own) emit("show", own);
  else if (origin) emit("show", { ...origin, installs });
};

/** Pressed while another one was added. They follow by themselves. */
const waiting = shallowRef<Row[]>([]);
const isWaiting = ({ key }: Row) => waiting.value.some((row) => row.key === key);

function act(row: Row) {
  const { key, own, origin, action, profile } = row;
  if (!action || isWaiting(row) || isBusy(row)) return;
  if (skills.busy) return void (waiting.value = [...waiting.value, row]);
  if (!own) added.add(key);
  if (profile) void skills.addProfile(profile);
  else if (origin) void skills.addNow(origin);
}

const isBusy = ({ origin, profile }: Row) =>
  !!skills.busy && skills.busy === (profile?.id ?? (origin && keyOf(origin)));

watch(
  () => !skills.busy && !skills.doubted && !skills.replacing,
  (isFree) => {
    if (!isFree) return;
    const [next, ...others] = waiting.value;
    // After a failure the user decides, and has to see why.
    waiting.value = skills.problem ? [] : others;
    if (next && !skills.problem) act(next);
  },
);

/** The row under the pointer stays there when the skills of the project above it change. */
watch(
  () => skills.inProject,
  async () => {
    const row = active.value?.own ? null : list.value?.querySelector("[aria-selected=true]");
    const before = row?.getBoundingClientRect().top;
    await nextTick();
    if (row?.isConnected && before) list.value?.scrollBy({ top: row.getBoundingClientRect().top - before });
  },
);

function labelOf(row: Row): string | undefined {
  if (isWaiting(row)) return "Next…";
  if (!isBusy(row)) return row.action;
  if (skills.progress) return `Adding ${skills.progress.done + 1} of ${skills.progress.total}…`;
  return row.own ? "Updating…" : "Adding…";
}

function handleKey(event: KeyboardEvent) {
  if (event.isComposing) return;
  const { length } = rows.value;
  const step = event.key === "ArrowDown" ? 1 : event.key === "ArrowUp" ? -1 : 0;
  const row = active.value;
  if (step !== 0 && length > 0) activeKey.value = rows.value[(activeIndex.value + step + length) % length].key;
  else if (event.key === "Enter" && row) (hasMainModifier(event) && row.action ? act : show)(row);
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
      <button type="button" class="write" @click="emit('profile', skills.makeProfile())">New profile</button>
      <button v-if="projects.openPath" type="button" class="write" @click="emit('write')">Write a skill</button>
    </div>

    <p v-if="skills.problem" class="note problem" role="alert">{{ skills.problem }}</p>

    <!-- Pressing the mouse here must not take the focus out of the search. -->
    <div :id="id" ref="list" class="list" role="listbox" aria-label="Skills" @mousedown.prevent>
      <div v-if="projects.openPath && !words && skills.inProject.length === 0">
        <p class="heading-of">{{ here }}</p>
        <p class="there none">No skills yet. Add one from below, or write your own.</p>
      </div>
      <div v-for="group in groups" :key="group.title" role="group" :aria-label="group.title">
        <p class="heading-of" role="presentation">
          {{ group.title }}
          <span
            v-if="group.rows[0].row.own && !words && skills.cost.skills > 0"
            title="Agents always read the names and the descriptions. Estimated with 4 characters for each token."
          >
            about {{ tokenCount(skills.cost.tokens) }} tokens in every chat (estimate)
          </span>
        </p>
        <div :class="{ there: group.rows[0].row.own }" role="presentation">
          <div
            v-for="{ row, index } in group.rows"
            :id="`${id}-${index}`"
            :key="row.key"
            class="entry rich"
            :class="{ active: index === activeIndex }"
            role="option"
            :aria-selected="index === activeIndex"
            @mousemove="activeKey = row.key"
            @click="show(row)"
          >
            <NameTile v-if="!row.profile" :name="row.name" />
            <span v-else class="stack"><Layers :size="16" aria-hidden="true" /></span>
            <span class="lines">
              <span class="title">
                {{ row.name }}
                <CheckCircle v-if="row.own" class="there-mark" :size="13" aria-hidden="true" />
              </span>
              <span class="second">
                <span v-if="row.own?.isEdited" class="warn">Edited</span>
                <span class="long" :title="row.line">{{ row.line }}</span>
                <span v-if="row.installs" :title="`${row.installs.toLocaleString('en')} installs`">
                  {{ tokenCount(row.installs) }} installs
                </span>
              </span>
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
            <IconButton
              v-if="row.own"
              small
              class="remove"
              tabindex="-1"
              :icon="Trash2"
              :label="`Remove ${row.name}`"
              :disabled="!!skills.busy"
              @click.stop="emit('remove', row.own)"
            />
            <button
              v-if="isBusy(row) || row.action"
              type="button"
              class="action"
              :class="{ update: row.own, busy: isBusy(row) || isWaiting(row), wide: !row.own }"
              tabindex="-1"
              :disabled="isBusy(row) || isWaiting(row)"
              :aria-label="`${row.action} ${row.name}`"
              @click.stop="act(row)"
            >
              {{ labelOf(row) }}
            </button>
            <span v-else-if="row.isAdded" class="is-there"><Check :size="12" aria-hidden="true" />Added</span>
          </div>
          <button
            v-if="group.rows[0].row.own && hidesSome"
            type="button"
            class="write all"
            tabindex="-1"
            @click="showsAll = true"
          >
            Show all {{ skills.inProject.length }}
          </button>
        </div>
      </div>

      <p v-if="isSearching" class="note" role="status">Searching skills.sh…</p>
      <p v-else-if="words && (searchProblem || rows.length === 0)" class="note">
        {{ searchProblem || `No skill matches “${query.trim()}”.` }}
      </p>
      <p v-else-if="!words && skills.offline" class="note">{{ skills.offline }}</p>
      <RowSkeleton v-else-if="!words && !skills.popular" label="Loading what is popular" :rows="4" />
    </div>

    <footer class="footer">
      <span class="hint">
        {{
          projects.openPath
            ? "Anyone can publish on skills.sh. Open a skill to read it first."
            : "Open a project to add skills to it."
        }}
      </span>
      <span class="keys" aria-hidden="true">
        <span><kbd>↑</kbd><kbd>↓</kbd> Choose</span>
        <span><kbd>↵</kbd> Open</span>
        <span v-if="active?.action"
          ><kbd>{{ isMac ? "⌘↵" : "Ctrl ↵" }}</kbd> {{ active.action }}</span
        >
        <span v-if="active?.origin"
          ><kbd>{{ shortcutLabel("D") }}</kbd> Favorite</span
        >
      </span>
    </footer>
  </section>
</template>

<style scoped src="../../../ui/list-page.css"></style>
<style scoped src="../../../ui/list-groups.css"></style>
<style scoped src="../../../ui/rich-rows.css"></style>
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
  background: var(--bg-hover);
  color: var(--text-primary);
}

.all {
  /* In line with the names. */
  margin: var(--space-1) 0 var(--space-1) var(--space-6);
  background: none;
}

.none {
  margin: 0;
  padding: var(--space-3);
  color: var(--text-secondary);
}

.update {
  color: var(--accent-text);
}

.busy {
  background: none;
  color: var(--text-tertiary);
  pointer-events: none;
}

/* So that the numbers stay in one line, whatever the button says. */
.wide,
.entry > .is-there {
  justify-content: center;
  min-width: 68px;
}

/* A profile is several skills, so it has no letter. */
.stack {
  display: grid;
  flex: none;
  place-items: center;
  width: 32px;
  height: 32px;
  border-radius: var(--radius-medium);
  background: var(--bg-selected);
  color: var(--text-secondary);
}

.there-mark {
  margin-left: 2px;
  vertical-align: -2px;
}

.star {
  display: grid;
  place-items: center;
  width: 24px;
  height: 24px;
  padding: 0;
  color: var(--text-tertiary);
}

/* Only the row in use has them, so that the list stays quiet. */
.entry:not(.active) > :is(.star, .remove) {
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
