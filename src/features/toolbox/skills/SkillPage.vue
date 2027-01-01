<script setup lang="ts">
import { computed, onMounted, shallowRef, useTemplateRef } from "vue";
import { ArrowLeft, Star } from "reicon-vue";
import { isMac } from "../../../lib/platform";
import { tokenCount } from "../../../lib/token-count";
import Button from "../../../ui/Button.vue";
import IconButton from "../../../ui/IconButton.vue";
import FileIcon from "../../../ui/file-icons/FileIcon.vue";
import ExternalLink from "../../../ui/markdown/ExternalLink.vue";
import NameTile from "../../../ui/NameTile.vue";
import MarkdownText from "../../../ui/markdown/MarkdownText.vue";
import { projectApi } from "../../project/api";
import { baseName, useProjectStore } from "../../project/project-store";
import { skillsApi, type Audit, type ProjectSkill, type SkillDetails, type SkillId } from "./skills-api";
import { keyOf, textOf, useSkillsStore } from "./skills-store";

/** All there is to know about one skill, before and after it is added. */
const { skill } = defineProps<{ skill: ProjectSkill | (SkillId & { name: string; installs?: number }) }>();
const emit = defineEmits<{
  close: [];
  show: [skill: SkillId & { name: string }];
  remove: [skill: ProjectSkill];
  /** In the editor, by its path in the project. */
  open: [path: string];
}>();

const projects = useProjectStore();
const skills = useSkillsStore();
const page = useTemplateRef<HTMLElement>("page");
const details = shallowRef<SkillDetails | null>(null);
const problem = shallowRef("");
const audits = shallowRef<Audit[] | null>(null);
const auditProblem = shallowRef("");

/** This page shows the files in the project, and not those of the repository. */
const local = computed(() => ("places" in skill ? skill : null));
const origin = computed(() =>
  skill.source ? { source: skill.source, skillId: skill.skillId, name: skill.name } : null,
);
const installed = computed(() => local.value ?? (origin.value ? skills.installed(origin.value) : undefined));
const canUpdate = computed(() => !!installed.value && skills.hasUpdate(installed.value));
const isBusy = computed(() => skills.busy === keyOf(skill));
const isFavorite = computed(() => !!origin.value && !!skills.favorite(origin.value));

async function load() {
  problem.value = "";
  try {
    if (local.value && projects.openPath)
      details.value = await skillsApi.open(projects.openPath, local.value.places[0]);
    else if (origin.value) details.value = await skillsApi.look(origin.value);
  } catch (reason) {
    problem.value = textOf(reason);
  }
}

async function loadAudits() {
  if (!origin.value) return;
  try {
    audits.value = await skillsApi.audits(origin.value);
  } catch (reason) {
    auditProblem.value = textOf(reason);
  }
}

const STATUS: Record<string, string> = { pass: "Passed", warn: "Warning", fail: "Failed" };
const days = new Intl.DateTimeFormat("en", { dateStyle: "medium" });
const dayOf = (time: string) => (Number.isNaN(Date.parse(time)) ? "" : days.format(new Date(time)));

const MOST_FILES = 8;
const showsAll = shallowRef(false);
const scripts = computed(() => details.value?.files.filter(({ isScript }) => isScript).length ?? 0);
/** Those that can be run come first, because they matter most. */
const files = computed(() => {
  const all = [...(details.value?.files ?? [])].sort((a, b) => Number(b.isScript) - Number(a.isScript));
  return showsAll.value ? all : all.slice(0, Math.max(MOST_FILES, scripts.value));
});
const sizeOf = (bytes: number) => (bytes < 1024 ? `${bytes} B` : `${Math.round(bytes / 1024).toLocaleString("en")} KB`);

/** Where a file can be read, as it is in this version. */
function addressOf(path: string): string | null {
  const { commit, folder } = details.value ?? {};
  if (!commit || !origin.value) return null;
  const parts = [folder, path].filter(Boolean).join("/").split("/").map(encodeURIComponent);
  return `https://github.com/${origin.value.source}/blob/${commit}/${parts.join("/")}`;
}

/** The editor shows the files of the worktree of a chat, which can have other skills. */
const canEdit = computed(() => !!local.value && !projects.worktree);

const facts = computed(() =>
  [
    "installs" in skill && skill.installs ? `${tokenCount(skill.installs)} installs` : "",
    details.value?.license ?? (details.value && origin.value && !local.value ? "No license" : ""),
    local.value?.places.join(" and ") ?? "",
    local.value?.isEdited ? "Edited after it was added" : "",
  ].filter(Boolean),
);

async function reveal() {
  if (!local.value || !projects.openPath) return;
  try {
    await projectApi.reveal(`${projects.openPath}/${local.value.places[0]}/SKILL.md`);
  } catch (reason) {
    problem.value = textOf(reason);
  }
}

void load();
void loadAudits();
onMounted(() => page.value?.focus({ preventScroll: true }));
</script>

<template>
  <!-- Takes the focus, so that the arrows scroll it. -->
  <article ref="page" class="scroll" tabindex="0" :aria-label="skill.name" @keydown.esc="emit('close')">
    <div class="page">
      <header class="header">
        <IconButton small class="back" :icon="ArrowLeft" label="Back to the skills" @click="emit('close')" />
        <NameTile :name="details?.name || skill.name" />
        <h2 class="heading">{{ details?.name || skill.name }}</h2>
        <button
          v-if="origin"
          type="button"
          class="star"
          :class="{ starred: isFavorite }"
          :aria-label="isFavorite ? 'Remove from the favorites' : 'Add to the favorites'"
          :title="isFavorite ? 'Remove from the favorites' : 'Add to the favorites'"
          @click="skills.toggleFavorite(origin, details?.hash)"
        >
          <Star :size="16" :weight="isFavorite ? 'Filled' : 'Outline'" aria-hidden="true" />
        </button>
        <Button v-if="installed" :disabled="!!skills.busy" @click="emit('remove', installed)">Remove</Button>
        <Button v-if="canEdit && local" @click="emit('open', `${local.places[0]}/SKILL.md`)">Edit</Button>
        <Button v-if="local && canUpdate && origin" variant="primary" @click="emit('show', origin)">See update</Button>
        <Button
          v-else-if="!local && origin && projects.openPath && (!installed || canUpdate)"
          variant="primary"
          :disabled="!details || !!skills.busy"
          @click="details && skills.add(origin, details)"
        >
          {{ isBusy ? "Adding…" : canUpdate ? "Update" : `Add to ${projects.project?.name ?? "project"}` }}
        </Button>
      </header>

      <p v-if="problem || skills.problem" class="problem" role="alert">
        {{ problem || skills.problem }}
        <Button v-if="problem && !details" @click="load">Try again</Button>
      </p>
      <p v-else-if="!details" class="quiet" role="status">Loading…</p>

      <p v-if="details || local" class="description">{{ details?.description || local?.description }}</p>
      <p class="facts">
        <ExternalLink v-if="origin" class="source" :href="`https://github.com/${origin.source}`">
          {{ origin.source }}
        </ExternalLink>
        <span v-for="fact in facts" :key="fact">{{ fact }}</span>
        <button v-if="local" type="button" class="link" @click="reveal">
          {{ isMac ? "Show in Finder" : "Show in the file manager" }}
        </button>
      </p>

      <section v-if="origin">
        <h3 class="part">Checks on skills.sh</h3>
        <p v-if="auditProblem" class="quiet">{{ auditProblem }}</p>
        <p v-else-if="!audits" class="quiet" role="status">Asking skills.sh…</p>
        <p v-else-if="audits.length === 0" class="quiet">Nobody has checked this skill yet.</p>
        <ul v-else class="rows">
          <li v-for="audit in audits" :key="audit.provider" class="audit">
            <span class="provider">{{ audit.provider }}</span>
            <span class="status" :class="audit.status">{{ STATUS[audit.status] ?? audit.status }}</span>
            <span class="summary" :title="audit.summary">{{ audit.summary }}</span>
            <span class="side">{{ dayOf(audit.auditedAt) }}</span>
          </li>
        </ul>
      </section>

      <template v-if="details">
        <section>
          <h3 class="part">
            {{ details.files.length === 1 ? "1 file" : `${details.files.length} files` }}
            <span v-if="scripts > 0" class="warn">
              {{
                scripts === 1 ? "1 is a script that an agent can run" : `${scripts} are scripts that an agent can run`
              }}
            </span>
          </h3>
          <ul class="rows">
            <li v-for="file in files" :key="file.path" class="file">
              <FileIcon :name="baseName(file.path)" :size="14" />
              <span class="path">
                <ExternalLink v-if="addressOf(file.path)" :href="addressOf(file.path) ?? ''">{{
                  file.path
                }}</ExternalLink>
                <template v-else>{{ file.path }}</template>
              </span>
              <span v-if="file.isScript" class="warn">Script</span>
              <span class="side">{{ sizeOf(file.size) }}</span>
            </li>
          </ul>
          <button v-if="files.length < details.files.length" type="button" class="link more" @click="showsAll = true">
            Show all {{ details.files.length }} files
          </button>
        </section>

        <section>
          <h3 class="part">Instructions</h3>
          <!-- Not as a page: raw HTML then stays text, so a comment that only the agent would read shows too. -->
          <MarkdownText class="text" :source="details.text" />
        </section>
      </template>
    </div>
  </article>
</template>

<style scoped>
.scroll {
  height: calc(100% - var(--space-4));
  margin-top: var(--space-4);
  outline: none;
  overflow-y: auto;
  overscroll-behavior: contain;
}

.page {
  display: grid;
  gap: var(--space-4);
  max-width: calc(var(--composer-width) + 2 * var(--space-3));
  margin-inline: auto;
  padding: 0 var(--space-6) calc(var(--bottom-bar-clearance) + var(--space-4));
  font-size: var(--text-small);
}

.page > * {
  min-width: 0;
}

.header {
  display: flex;
  align-items: center;
  gap: var(--space-2);
}

.back {
  flex: none;
  margin-left: -7px;
}

.heading {
  flex: 1;
  min-width: 0;
  margin: 0;
  overflow: hidden;
  font-size: var(--text-subtitle);
  font-weight: 600;
  letter-spacing: -0.01em;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.star,
.link {
  padding: 0;
  border: 0;
  background: none;
  color: var(--text-tertiary);
  font: inherit;
  transition: color var(--duration-fast) var(--ease-out);
}

.star {
  display: grid;
  flex: none;
  place-items: center;
  width: 28px;
  height: 28px;
}

:is(.star, .link):hover {
  color: var(--text-primary);
}

.starred,
.starred:hover {
  color: var(--accent-text);
}

.description,
.facts,
.quiet,
.problem {
  margin: 0;
}

.description {
  color: var(--text-secondary);
  font-size: 14px;
  line-height: 1.55;
  user-select: text;
  -webkit-user-select: text;
}

.facts {
  display: flex;
  flex-wrap: wrap;
  gap: var(--space-1) var(--space-4);
  color: var(--text-tertiary);
}

.source {
  color: var(--accent-text);
  text-decoration: none;
}

.source:hover,
.path a:hover {
  text-decoration: underline;
  text-underline-offset: 3px;
}

.quiet {
  color: var(--text-tertiary);
}

.problem {
  display: flex;
  align-items: center;
  gap: var(--space-3);
  color: var(--text-danger);
}

.part {
  display: flex;
  gap: var(--space-3);
  margin: var(--space-3) 0 var(--space-2);
  font-size: var(--text-small);
  font-weight: 600;
}

.part .warn {
  font-weight: 400;
}

.warn {
  color: var(--text-warning);
}

.rows {
  margin: 0;
  padding: var(--space-1) var(--space-3);
  border-radius: var(--radius-large);
  background: var(--bg-hover);
  list-style: none;
}

.audit,
.file {
  display: flex;
  align-items: center;
  gap: var(--space-3);
  min-height: 28px;
}

.provider {
  flex: none;
  width: 150px;
}

.status {
  flex: none;
  width: 60px;
  color: var(--text-secondary);
}

.status.pass {
  color: var(--text-success);
}

.status.warn {
  color: var(--text-warning);
}

.status.fail {
  color: var(--text-danger);
}

.summary,
.path {
  flex: 1;
  min-width: 0;
  overflow: hidden;
  color: var(--text-secondary);
  text-overflow: ellipsis;
  white-space: nowrap;
}

.path a {
  color: inherit;
  text-decoration: none;
}

.side {
  flex: none;
  color: var(--text-tertiary);
  font-size: 12px;
  font-variant-numeric: tabular-nums;
}

.more {
  height: 28px;
}

.text {
  color: var(--text-secondary);
  font-size: 14px;
  user-select: text;
  -webkit-user-select: text;
}
</style>
