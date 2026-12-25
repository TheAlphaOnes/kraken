<script setup lang="ts">
import { storeToRefs } from "pinia";
import { nextTick, shallowRef, useTemplateRef } from "vue";
import { useOpenFilesStore } from "../../features/editor/open-files-store";
import type { Match } from "../../features/project/api";
import FileTree from "../../features/project/FileTree.vue";
import ProjectSearch from "../../features/project/ProjectSearch.vue";
import { useProjectStore } from "../../features/project/project-store";

/** The files of the project, and the search in them, which takes the place of the tree. */
const emit = defineEmits<{ open: [path: string, place?: Pick<Match, "line" | "column" | "length">] }>();

const { folder } = storeToRefs(useProjectStore());
const openFiles = useOpenFilesStore();
const { activePath } = storeToRefs(openFiles);

const tree = useTemplateRef("tree");
const search = useTemplateRef("search");
const isSearching = shallowRef(false);

async function searchProject(text?: string) {
  isSearching.value = true;
  await nextTick(); // What is hidden cannot take the focus.
  void search.value?.focus(text);
}

defineExpose({
  findFile: async () => {
    isSearching.value = false;
    await nextTick();
    tree.value?.focusSearch();
  },
  searchProject,
});
</script>

<template>
  <FileTree
    v-show="!isSearching"
    ref="tree"
    :active-path="activePath"
    @search="searchProject()"
    @open="emit('open', $event)"
    @open-aside="openFiles.openAside"
    @renamed="openFiles.handleRename"
    @removed="openFiles.handleRemoval"
  />
  <ProjectSearch
    v-if="folder"
    v-show="isSearching"
    ref="search"
    @open="(path, place) => emit('open', path, place)"
    @close="isSearching = false"
  />
</template>
