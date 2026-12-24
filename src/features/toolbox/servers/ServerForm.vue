<script setup lang="ts">
import { computed, nextTick, onMounted, reactive, shallowRef, useId, useTemplateRef } from "vue";
import { Add, ArrowLeft, MinusCircle } from "reicon-vue";
import { hasMainModifier } from "../../../lib/platform";
import Button from "../../../ui/Button.vue";
import ChoiceGroup from "../../../ui/ChoiceGroup.vue";
import IconButton from "../../../ui/IconButton.vue";
import type { Server } from "./api";
import { readServers, showsKey, writeRuns, type ReadServer } from "./read-server";
import { useServersStore } from "./servers-store";

/** Adds a server, or changes one. Rust asks the user before anything new can run. */
const { server } = defineProps<{ server?: Server }>();
const emit = defineEmits<{ close: [] }>();

const SCOPES = [
  { value: "all", label: "All projects" },
  { value: "project", label: "This project" },
] as const;

const store = useServersStore();
const id = useId();
const form = useTemplateRef<HTMLElement>("form");
const text = shallowRef(server ? writeRuns(server.runs) : "");
/** Null until the user writes one, so that it follows what the server runs. */
const ownName = shallowRef<string | null>(server?.name ?? null);
const scope = shallowRef<(typeof SCOPES)[number]["value"]>(server?.project ? "project" : "all");
const problem = shallowRef("");
const isBusy = shallowRef(false);

/** An old value is in the keychain, and the page does not know it. */
const values = reactive<{ key: number; name: string; value: string; isKept: boolean }[]>([]);
let lastKey = 0;
const addValue = (name = "", value = "", isKept = false) => values.push({ key: ++lastKey, name, value, isKept });
server?.values.forEach((name) => addValue(name, "", true));

/** One text can have several servers. They follow one after the other. */
const waiting = shallowRef<ReadServer[]>([]);

const read = computed(() => {
  if (!text.value.trim()) return null;
  try {
    return readServers(text.value)[0];
  } catch {
    return null; // Told when the user leaves the field, not while they still write.
  }
});
const name = computed(() => ownName.value ?? read.value?.name ?? "");
const isAddress = computed(() => read.value?.runs.type === "address");
const canSave = computed(() => !isBusy.value && !!read.value && !!name.value.trim());

/** Puts what the text says into the fields, so that only the command or the address stays. */
function take(): boolean {
  problem.value = "";
  if (!text.value.trim()) return true;
  try {
    const [first, ...others] = readServers(text.value);
    fill(first);
    if (others.length > 0) waiting.value = others;
    return true;
  } catch (reason) {
    problem.value = store.textOf(reason);
    return false;
  }
}

function fill(found: ReadServer) {
  const plain = writeRuns(found.runs);
  // A name that the text itself has is better than a guess from the command.
  if (plain !== text.value.trim() && ownName.value === null) ownName.value = found.name;
  text.value = plain;
  for (const [name, value] of found.values) {
    const known = values.find((known) => known.name === name);
    if (known && value) [known.value, known.isKept] = [value, false];
    else if (!known) addValue(name, value);
  }
}

/** After a paste, the fields are filled at once. The paste event itself comes before the text is there. */
async function handleInput(event: Event) {
  if ((event as InputEvent).inputType !== "insertFromPaste") return;
  await nextTick();
  if (!text.value.trim() || !take()) return;
  await nextTick();
  const empty = [...(form.value?.querySelectorAll<HTMLInputElement>("input[type=password]") ?? [])];
  (empty.find((field) => !field.value && !field.placeholder.startsWith("Kept")) ?? nameField())?.focus();
}

const nameField = () => form.value?.querySelector<HTMLInputElement>(".name-field");

async function addEmpty() {
  addValue();
  await nextTick();
  form.value?.querySelector<HTMLInputElement>(".value:last-of-type input")?.focus();
}

async function removeValue(key: number) {
  values.splice(
    values.findIndex((value) => value.key === key),
    1,
  );
  await nextTick();
  form.value?.querySelector<HTMLElement>(".add-value")?.focus();
}

async function save() {
  if (!canSave.value || !take() || !read.value) return;
  isBusy.value = true;
  try {
    const saved = await store.save(server?.id ?? null, {
      name: name.value.trim(),
      runs: read.value.runs,
      // An empty row is not a value.
      values: values
        .filter(({ name, value }) => name.trim() || value)
        .map(({ name, value, isKept }): [string, string | null] => [name, isKept && !value ? null : value]),
      isForProject: scope.value === "project",
    });
    if (saved) next();
  } catch (reason) {
    problem.value = store.textOf(reason);
  } finally {
    isBusy.value = false;
  }
}

function next() {
  const [first, ...others] = waiting.value;
  if (!first) return emit("close");
  waiting.value = others;
  values.splice(0);
  [text.value, ownName.value] = ["", null];
  fill(first);
}

function handleKey(event: KeyboardEvent) {
  if (event.isComposing) return;
  if (event.key === "Escape") emit("close");
  else if (event.key === "Enter" && (hasMainModifier(event) || (event.target as HTMLElement).tagName === "INPUT"))
    void save();
  else return;
  event.preventDefault();
}

onMounted(() => form.value?.querySelector<HTMLElement>("textarea")?.focus());
</script>

<template>
  <section ref="form" class="page" :aria-label="server ? `Edit ${server.name}` : 'Add a server'" @keydown="handleKey">
    <header class="header">
      <IconButton class="to-list" :icon="ArrowLeft" label="Back" @click="emit('close')" />
      <h2 class="heading">{{ server ? `Edit ${server.name}` : "Add a server" }}</h2>
    </header>

    <div class="body">
      <label class="label" :for="`${id}-text`">Command or address</label>
      <textarea
        :id="`${id}-text`"
        v-model="text"
        class="input code text"
        rows="2"
        placeholder="npx -y @scope/server, https://example.com/mcp, or JSON"
        autocapitalize="off"
        spellcheck="false"
        @input="handleInput"
        @change="take"
      />
      <p v-if="read && showsKey(read.runs)" class="about">
        This has a key in it, which other programs can see. Use a value below, if the server takes one.
      </p>
      <p v-else class="about">Paste what its instructions show. The JSON for another app works too.</p>

      <label class="label" :for="`${id}-name`">Name</label>
      <input
        :id="`${id}-name`"
        class="input name-field"
        type="text"
        :value="name"
        maxlength="40"
        placeholder="my-server"
        autocomplete="off"
        autocapitalize="off"
        spellcheck="false"
        @input="ownName = ($event.target as HTMLInputElement).value || null"
      />

      <h3 class="label">{{ isAddress ? "Headers" : "Variables" }}</h3>
      <div class="values">
        <div v-for="value in values" :key="value.key" class="value">
          <input
            v-model="value.name"
            class="input code"
            type="text"
            :placeholder="isAddress ? 'Authorization' : 'API_KEY'"
            aria-label="Name of the value"
            autocomplete="off"
            autocapitalize="off"
            spellcheck="false"
            @input="value.isKept = false"
          />
          <input
            v-model="value.value"
            class="input code"
            type="password"
            :placeholder="value.isKept ? 'Kept as it is' : isAddress ? 'Bearer …' : 'Value'"
            :aria-label="`Value of ${value.name || 'the new one'}`"
            autocomplete="off"
          />
          <IconButton
            small
            :icon="MinusCircle"
            :label="`Remove ${value.name || 'it'}`"
            @click="removeValue(value.key)"
          />
        </div>
        <button type="button" class="back add-value" @click="addEmpty">
          <Add :size="14" aria-hidden="true" /> {{ isAddress ? "Add a header" : "Add a variable" }}
        </button>
      </div>
      <p class="about">Values are kept in the keychain of this computer. Agents get the tools, not the values.</p>

      <h3 class="label">Use it in</h3>
      <ChoiceGroup v-model="scope" class="scope" :options="SCOPES" label="Use it in" />
    </div>

    <footer class="actions">
      <p v-if="problem" class="about problem" role="alert">{{ problem }}</p>
      <p v-else-if="waiting.length > 0" class="about">
        {{ waiting.length === 1 ? "One more server follows" : `${waiting.length} more servers follow` }} from this text.
      </p>
      <Button @click="emit('close')">Cancel</Button>
      <Button variant="primary" :disabled="!canSave" @click="save">{{ server ? "Save" : "Add server" }}</Button>
    </footer>
  </section>
</template>

<style scoped src="../../../ui/list-page.css"></style>
<style scoped src="./server-step.css"></style>
<style scoped>
.text {
  height: auto;
  padding-block: var(--space-2);
  line-height: 1.6;
  resize: none;
  user-select: text;
}

.values {
  display: grid;
  gap: var(--space-2);
  justify-items: start;
}

.value {
  display: grid;
  grid-template-columns: 2fr 3fr auto;
  align-items: center;
  gap: var(--space-2);
  width: 100%;
}

.add-value {
  display: flex;
  align-items: center;
  gap: var(--space-2);
  height: var(--control-size);
  color: var(--text-secondary);
}

.scope {
  width: max-content;
}
</style>
