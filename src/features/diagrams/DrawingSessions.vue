<script setup lang="ts">
import { storeToRefs } from "pinia";
import { computed, shallowRef } from "vue";
import ConfirmDialog from "../../ui/ConfirmDialog.vue";
import { SidebarRight } from "reicon-vue";
import IconButton from "../../ui/IconButton.vue";
import SessionList from "../../ui/SessionList.vue";
import { useDrawingsStore } from "./drawings-store";

/** `isAside`: the list is an app of the right sidebar, and opens them there. */
const { isAside = false } = defineProps<{ isAside?: boolean }>();

const store = useDrawingsStore();
const { drawings: all, inCenter, active } = storeToRefs(store);
/** The center lists those beside it too, and a click brings them there. */
const drawings = computed(() => (isAside ? inCenter.value : all.value));
const { create, open, setAside, rename, remove } = store;

const pendingRemoval = shallowRef<string | null>(null);

const items = computed(() => drawings.value.map(({ id, name, preview }) => ({ id, title: name, preview })));
const removalTitle = computed(() => drawings.value.find(({ id }) => id === pendingRemoval.value)?.name ?? "");

function requestRemoval(id: string) {
  const drawing = drawings.value.find((candidate) => candidate.id === id);
  // An empty drawing holds nothing to lose.
  if (drawing?.isEmpty) remove(id);
  else pendingRemoval.value = id;
}

function confirmRemoval() {
  if (pendingRemoval.value) remove(pendingRemoval.value);
  pendingRemoval.value = null;
}
</script>

<template>
  <SessionList
    title="Drawings"
    create-label="New drawing"
    remove-label="Delete"
    renames
    :items="items"
    :active-id="isAside ? null : (active?.id ?? null)"
    @create="create(isAside)"
    @select="isAside ? setAside($event) : open($event)"
    @rename="rename"
    @remove="requestRemoval"
  >
    <template v-if="!isAside" #actions="{ item }">
      <IconButton
        v-if="!store.aside.has(item.id)"
        small
        :icon="SidebarRight"
        label="Move to the sidebar"
        @click="setAside(item.id)"
      />
    </template>
  </SessionList>
  <ConfirmDialog
    v-if="pendingRemoval"
    title="Delete this drawing?"
    is-danger
    confirm-label="Delete drawing"
    @confirm="confirmRemoval"
    @cancel="pendingRemoval = null"
  >
    <strong>{{ removalTitle }}</strong> goes to the Trash.
  </ConfirmDialog>
</template>
