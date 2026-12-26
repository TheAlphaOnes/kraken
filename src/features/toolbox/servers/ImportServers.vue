<script setup lang="ts">
import { computed, onMounted, reactive, shallowRef, useId, useTemplateRef, watch } from "vue";
import { ArrowLeft, CheckCircle, Magnifier } from "reicon-vue";
import { storeToRefs } from "pinia";
import { hasMainModifier, shortcutLabel } from "../../../lib/platform";
import Button from "../../../ui/Button.vue";
import CheckBox from "../../../ui/CheckBox.vue";
import IconButton from "../../../ui/IconButton.vue";
import { inGroups } from "../../../ui/list-groups";
import { useProjectStore } from "../../project/project-store";
import { serversApi, type FoundServer } from "./api";
import { useServersStore } from "./servers-store";

/** Copies servers from the settings of the user's agents. Those settings stay as they are. */
const emit = defineEmits<{ close: [] }>();

const store = useServersStore();
const { openPath } = storeToRefs(useProjectStore());
const id = useId();
const field = useTemplateRef<HTMLInputElement>("field");
const list = useTemplateRef<HTMLElement>("list");
/** Null until they are read. */
const found = shallowRef<FoundServer[] | null>(null);
const problems = shallowRef<string[]>([]);
const chosen = reactive(new Set<string>());
const query = shallowRef("");
const isBusy = shallowRef(false);

const canChoose = (server: FoundServer) => !server.problem && !server.isKnown;
const shown = computed(() => {
  const wanted = query.value.trim().toLowerCase();
  return (
    (found.value ?? [])
      .filter(({ name, line, sources }) => `${name} ${line} ${sources.join(" ")}`.toLowerCase().includes(wanted))
      .map((server) => ({ ...server, group: server.isKnown ? "In your list already" : "Can be imported" }))
      // Here the user looks for what is missing.
      .sort((a, b) => Number(a.isKnown) - Number(b.isKnown))
  );
});
const groups = computed(() => inGroups(shown.value));
const active = shallowRef(0);
watch(query, () => (active.value = 0));
watch(active, () => list.value?.querySelector("[data-active=true]")?.scrollIntoView({ block: "nearest" }), {
  flush: "post",
});

function toggle(server: FoundServer) {
  if (!canChoose(server)) return;
  if (!chosen.delete(server.key)) chosen.add(server.key);
}

function handleKey(event: KeyboardEvent) {
  if (event.isComposing) return;
  const { length } = shown.value;
  const move = event.key === "ArrowDown" ? 1 : event.key === "ArrowUp" ? -1 : 0;
  if (move !== 0 && length > 0) active.value = (active.value + move + length) % length;
  else if (event.key === "Enter" && hasMainModifier(event)) void copy();
  else if (event.key === "Enter" && shown.value[active.value]) toggle(shown.value[active.value]);
  else if (event.key === "Escape" && query.value) query.value = "";
  else if (event.key === "Escape") emit("close");
  else return;
  event.preventDefault();
}

async function copy() {
  if (isBusy.value || chosen.size === 0) return;
  isBusy.value = true;
  problems.value = [];
  try {
    if ((await store.importAll([...chosen])) > 0) emit("close");
  } catch (reason) {
    problems.value = [store.textOf(reason)];
  } finally {
    isBusy.value = false;
  }
}

async function look() {
  if (!openPath.value) return;
  try {
    const result = await serversApi.found(openPath.value);
    [found.value, problems.value] = [result.servers, result.problems];
    result.servers.filter(canChoose).forEach(({ key }) => chosen.add(key));
  } catch (reason) {
    [found.value, problems.value] = [[], [store.textOf(reason)]];
  }
}

onMounted(() => {
  field.value?.focus({ preventScroll: true });
  void look();
});
</script>

<template>
  <section class="page" aria-label="Import servers">
    <header class="header">
      <IconButton :icon="ArrowLeft" label="Back to the servers" @click="emit('close')" />
      <h2 class="heading">Import from your agents</h2>
    </header>
    <label class="search">
      <Magnifier :size="16" aria-hidden="true" />
      <input
        ref="field"
        v-model="query"
        class="field"
        type="text"
        role="combobox"
        placeholder="Search what they have"
        aria-label="Search the servers of your agents"
        aria-expanded="true"
        :aria-controls="id"
        :aria-activedescendant="shown.length > 0 ? `${id}-${active}` : undefined"
        autocomplete="off"
        spellcheck="false"
        @keydown="handleKey"
      />
    </label>

    <p v-for="problem in problems" :key="problem" class="note problem" role="alert">{{ problem }}</p>

    <div
      :id="id"
      ref="list"
      class="list"
      role="listbox"
      aria-label="Servers"
      aria-multiselectable="true"
      @mousedown.prevent
    >
      <div v-for="group in groups" :key="group.title" role="group" :aria-label="group.title">
        <p class="heading-of" role="presentation">{{ group.title }}</p>
        <div :class="{ there: group.rows[0].row.isKnown }" role="presentation">
          <div
            v-for="{ row: server, index } in group.rows"
            :id="`${id}-${index}`"
            :key="server.key"
            class="entry server"
            :class="{ active: index === active, off: !canChoose(server) }"
            :data-active="index === active"
            role="option"
            :aria-selected="chosen.has(server.key)"
            :aria-disabled="!canChoose(server)"
            @mousemove="active = index"
            @click="toggle(server)"
          >
            <CheckCircle v-if="server.isKnown" class="there-mark" :size="14" aria-hidden="true" />
            <CheckBox
              v-else
              tabindex="-1"
              :aria-label="server.name"
              :disabled="!canChoose(server)"
              :on="chosen.has(server.key)"
              @click.stop
              @toggle="toggle(server)"
            />
            <span class="name">{{ server.name }}</span>
            <span class="line" :title="server.problem ?? server.line">{{ server.problem ?? server.line }}</span>
            <span class="age">{{ server.sources.join(", ") }}</span>
          </div>
        </div>
      </div>
      <p v-if="!found" class="note" role="status">Reading the settings of your agents…</p>
      <p v-else-if="found.length === 0" class="note">Your agents have no servers of their own.</p>
      <p v-else-if="shown.length === 0" class="note">No server matches “{{ query.trim() }}”.</p>
    </div>

    <footer class="actions">
      <p class="about">Your agents keep their settings. Values go to the keychain, and are not shown.</p>
      <span class="keys" aria-hidden="true">
        <span><kbd>↵</kbd> Choose</span>
        <span
          ><kbd>{{ shortcutLabel("↵") }}</kbd> Import</span
        >
      </span>
      <Button variant="primary" :disabled="isBusy || chosen.size === 0" @click="copy">
        {{ chosen.size > 1 ? `Import ${chosen.size} servers` : "Import" }}
      </Button>
    </footer>
  </section>
</template>

<style scoped src="../../../ui/list-page.css"></style>
<style scoped src="../../../ui/list-groups.css"></style>
<style scoped src="./server-step.css"></style>
<style scoped>
.server {
  height: 40px;
}

.name {
  flex: none;
  width: 160px;
  overflow: hidden;
  color: var(--text-primary);
  text-overflow: ellipsis;
  white-space: nowrap;
}

/* As wide as the box to check, so that the names are in one line. */
.there-mark {
  margin-inline: 1px;
}

.off :is(.name, .line) {
  color: var(--text-tertiary);
}

.off :deep(input) {
  opacity: 0.4;
}

.line {
  flex: 1;
  min-width: 0;
  overflow: hidden;
  color: var(--text-tertiary);
  font-size: 12px;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.actions .keys {
  padding-inline: var(--space-2);
  color: var(--text-tertiary);
  font-size: 12px;
}
</style>
