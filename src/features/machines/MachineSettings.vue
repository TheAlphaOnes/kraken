<script setup lang="ts">
import { computed, nextTick, onBeforeUnmount, onMounted, useTemplateRef } from "vue";
import { ChevronRight, Server } from "reicon-vue";
import Button from "../../ui/Button.vue";
import { useMachinesStore } from "./machines-store";

/** The other computers of the user. Each one opens its page. */
const machines = useMachinesStore();
const root = useTemplateRef<HTMLElement>("root");

const rows = computed(() =>
  machines.machines.map((machine) => {
    const count = [...machines.places.values()].filter((name) => name === machine.name).length;
    return {
      ...machine,
      isOnline: machines.states.get(machine.name)?.online ?? false,
      about: [machines.stateText(machine.name), count > 0 && (count === 1 ? "1 worktree" : `${count} worktrees`)]
        .filter(Boolean)
        .join(", "),
    };
  }),
);

const load = () => void machines.load();
onMounted(() => {
  load();
  // One can have been added in a terminal, or woken up.
  window.addEventListener("focus", load);
});
onBeforeUnmount(() => window.removeEventListener("focus", load));

/** The page of the machine is closed, so the keyboard goes back to where it was. */
async function focus(name: string) {
  await nextTick();
  const row = [...(root.value?.querySelectorAll<HTMLElement>("[data-machine]") ?? [])].find(
    ({ dataset }) => dataset.machine === name,
  );
  (row ?? root.value?.querySelector("button"))?.focus();
}
defineExpose({ focus });
</script>

<template>
  <div ref="root" class="settings">
    <ul v-if="rows.length > 0" class="list">
      <li v-for="row in rows" :key="row.name">
        <button
          type="button"
          class="row"
          :data-machine="row.name"
          @click="machines.page = { type: 'machine', name: row.name }"
        >
          <Server :size="18" aria-hidden="true" />
          <span class="text">
            <span class="name">{{ row.name }}</span>
            <span class="about">{{ row.about || row.address }}</span>
          </span>
          <span class="light" :class="{ online: row.isOnline }" aria-hidden="true" />
          <ChevronRight class="chevron" :size="14" aria-hidden="true" />
        </button>
      </li>
    </ul>
    <p v-else class="empty">
      Let agents work on a server or another computer of yours. Their files come here too, so you see and commit
      everything as always.
    </p>
    <p v-if="machines.error" class="problem" role="alert">{{ machines.error }}</p>
    <div class="add">
      <Button @click="machines.page = { type: 'add' }">Add a machine</Button>
    </div>
  </div>
</template>

<style scoped>
.settings {
  display: grid;
  gap: var(--space-3);
  min-width: 0;
}

/* The rows reach out, so that their icons are on the line of the other settings. */
.list {
  display: grid;
  gap: 2px;
  margin: 0 calc(-1 * var(--space-3));
  padding: 0;
  list-style: none;
}

.row {
  display: flex;
  align-items: center;
  gap: var(--space-3);
  width: 100%;
  min-height: 52px;
  padding: 6px var(--space-3);
  border: 0;
  border-radius: var(--radius-medium);
  background: none;
  color: inherit;
  font: inherit;
  font-size: var(--text-small);
  text-align: left;
  transition: background-color var(--duration-fast) var(--ease-out);
}

.row:hover {
  background: var(--bg-hover);
}

.row svg {
  flex: none;
}

.text {
  display: grid;
  flex: 1;
  min-width: 0;
}

.name {
  overflow: hidden;
  font-weight: 600;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.about {
  min-height: 1lh;
  color: var(--text-tertiary);
  font-size: 12px;
}

/* The words beside it say the same. */
.light {
  flex: none;
  width: 6px;
  height: 6px;
  border-radius: 50%;
  background: var(--text-tertiary);
}

.light.online {
  background: var(--text-success);
}

.chevron {
  color: var(--text-tertiary);
}

.empty,
.problem {
  margin: 0;
  color: var(--text-tertiary);
  font-size: var(--text-small);
}

.problem {
  color: var(--text-danger);
  overflow-wrap: anywhere;
}

.add {
  display: flex;
  margin-bottom: var(--space-3);
}
</style>
