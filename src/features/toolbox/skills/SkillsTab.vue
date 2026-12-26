<script setup lang="ts">
import { nextTick, shallowRef, useTemplateRef } from "vue";
import ConfirmDialog from "../../../ui/ConfirmDialog.vue";
import NewSkill from "./NewSkill.vue";
import SkillList from "./SkillList.vue";
import SkillPage from "./SkillPage.vue";
import SkillProfile from "./SkillProfile.vue";
import type { ListedSkill, ProjectSkill, SkillId } from "./skills-api";
import { useSkillsStore, type Profile } from "./skills-store";

/** The skills of the project, the favorites and skills.sh. A page of one takes the place of the list. */
const emit = defineEmits<{ open: [path: string] }>();

const skills = useSkillsStore();
const list = useTemplateRef("list");
/** One of the project shows its own files, and the other one those of its repository. */
const shown = shallowRef<ProjectSkill | (SkillId & Partial<ListedSkill> & { name: string }) | null>(null);
const isWriting = shallowRef(false);
const removing = shallowRef<ProjectSkill | null>(null);
const shownProfile = shallowRef<Profile | null>(null);
const removingProfile = shallowRef<Profile | null>(null);

async function goBack() {
  shown.value = null;
  isWriting.value = false;
  shownProfile.value = null;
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

function removeProfile() {
  if (removingProfile.value) skills.removeProfile(removingProfile.value.id);
  removingProfile.value = null;
  void goBack();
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
    <SkillList
      v-show="!shown && !isWriting && !shownProfile"
      ref="list"
      @show="shown = $event"
      @write="isWriting = true"
      @profile="shownProfile = $event"
      @remove="removing = $event"
    />
    <NewSkill v-if="isWriting" @close="goBack" @made="showMade" />
    <SkillProfile
      v-else-if="shownProfile"
      :key="shownProfile.id"
      :profile="shownProfile"
      @close="goBack"
      @remove="removingProfile = shownProfile"
    />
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
      :title="
        skills.doubted.length === 1 ? 'Add this skill anyway?' : `Add these ${skills.doubted.length} skills anyway?`
      "
      confirm-label="Add anyway"
      is-danger
      @confirm="skills.acceptDoubted"
      @cancel="skills.doubted = null"
    >
      A security check on skills.sh failed. Open a skill to read why.
      <template v-for="{ skill, failed } in skills.doubted" :key="`${skill.source}/${skill.skillId}`">
        <br /><strong>{{ skill.name }}</strong
        >: {{ failed.map(({ provider }) => provider).join(", ") }}
      </template>
    </ConfirmDialog>
    <ConfirmDialog
      v-if="removingProfile"
      title="Delete this profile?"
      confirm-label="Delete"
      is-danger
      @confirm="removeProfile"
      @cancel="removingProfile = null"
    >
      <strong>{{ removingProfile.name || "Untitled profile" }}</strong> goes. Its skills stay in your projects.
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
