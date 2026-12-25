<script setup lang="ts">
import { storeToRefs } from "pinia";
import { computed, shallowRef } from "vue";
import ConfirmDialog from "../../ui/ConfirmDialog.vue";
import SessionList from "../../ui/SessionList.vue";
import { useDrawingsStore } from "./drawings-store";

/** The user wants to see a drawing, and not only the list. */
const emit = defineEmits<{ open: [] }>();

const store = useDrawingsStore();
const { drawings, active } = storeToRefs(store);
const { create, open, rename, remove } = store;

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
    :active-id="active?.id ?? null"
    @create="(create(), emit('open'))"
    @select="(open($event), emit('open'))"
    @rename="rename"
    @remove="requestRemoval"
  />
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
