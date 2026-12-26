<script setup lang="ts">
import { nextTick, shallowRef, useTemplateRef } from "vue";
import ConfirmDialog from "../../../ui/ConfirmDialog.vue";
import NewSkill from "./NewSkill.vue";
import SkillList from "./SkillList.vue";
import SkillPage from "./SkillPage.vue";
import type { ListedSkill, ProjectSkill, SkillId } from "./skills-api";
import { useSkillsStore } from "./skills-store";

/** The skills of the project, the favorites and skills.sh. A page of one takes the place of the list. */
const emit = defineEmits<{ open: [path: string] }>();

const skills = useSkillsStore();
const list = useTemplateRef("list");
/** One of the project shows its own files, and the other one those of its repository. */
const shown = shallowRef<ProjectSkill | (SkillId & Partial<ListedSkill> & { name: string }) | null>(null);
const isWriting = shallowRef(false);
const removing = shallowRef<ProjectSkill | null>(null);

async function goBack() {
  shown.value = null;
  isWriting.value = false;
  await nextTick(); // A hidden field cannot take the focus.
  list.value?.focus();
}

async function remove() {
  const skill = removing.value;
  removing.value = null;
  if (!skill) return;
  await skills.remove(skill);
  if (!skills.problem) void goBack();
}

function replace() {
  const answer = skills.replacing;
  skills.replacing = null;
  if (answer) void skills.add(answer.skill, answer.details, true);
}

function accept() {
  const answer = skills.doubted;
  skills.doubted = null;
  if (answer) void skills.add(answer.skill, answer.details);
}

function showMade(skill: ProjectSkill | null) {
  isWriting.value = false;
  shown.value = skill;
}

skills.refresh();
</script>

<template>
  <div>
    <!-- Stays in place, so that the search and the position in the list do too. -->
    <SkillList v-show="!shown && !isWriting" ref="list" @show="shown = $event" @write="isWriting = true" />
    <NewSkill v-if="isWriting" @close="goBack" @made="showMade" />
    <SkillPage
      v-else-if="shown"
      :key="'places' in shown ? shown.places[0] : `${shown.source}/${shown.skillId}`"
      :skill="shown"
      @close="goBack"
      @show="shown = $event"
      @remove="removing = $event"
      @open="emit('open', $event)"
    />

    <ConfirmDialog
      v-if="skills.replacing"
      title="Replace this skill?"
      confirm-label="Replace"
      is-danger
      @confirm="replace"
      @cancel="skills.replacing = null"
    >
      <strong>{{ skills.replacing.skill.name }}</strong>
      <template v-if="skills.replacing.taken.isEdited"> was changed after it was added.</template>
      <template v-else-if="skills.replacing.taken.source">
        is in this project already, from {{ skills.replacing.taken.source }}.
      </template>
      <template v-else> is in this project already, and did not come from skills.sh.</template>
      The version in the project goes to the Trash.
    </ConfirmDialog>
    <ConfirmDialog
      v-if="skills.doubted"
      title="Add this skill anyway?"
      confirm-label="Add anyway"
      is-danger
      @confirm="accept"
      @cancel="skills.doubted = null"
    >
      <strong>{{ skills.doubted.skill.name }}</strong> did not pass a security check on skills.sh:
      {{ skills.doubted.failed.map(({ provider }) => provider).join(", ") }}. Open the skill to read why.
    </ConfirmDialog>
    <ConfirmDialog
      v-if="removing"
      title="Remove this skill?"
      confirm-label="Move to Trash"
      is-danger
      @confirm="remove"
      @cancel="removing = null"
    >
      <strong>{{ removing.name }}</strong>
      <template v-if="removing.isEdited"> was changed after it was added, and your changes go with it.</template>
      <template v-else> leaves this project.</template>
      It can be put back from the Trash.
    </ConfirmDialog>
  </div>
</template>
