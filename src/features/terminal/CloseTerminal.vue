<script setup lang="ts">
import { storeToRefs } from "pinia";
import ConfirmDialog from "../../ui/ConfirmDialog.vue";
import { useTerminalsStore } from "./terminals-store";

/** One for the whole app, because a terminal closes in the center and in the sidebar. */
const terminals = useTerminalsStore();
const { pendingClose } = storeToRefs(terminals);
</script>

<template>
  <ConfirmDialog
    v-if="pendingClose !== null"
    title="Close this terminal?"
    confirm-label="Close terminal"
    is-danger
    @confirm="terminals.close(pendingClose)"
    @cancel="pendingClose = null"
  >
    A program is still running in it. Closing the terminal stops the program.
  </ConfirmDialog>
</template>
