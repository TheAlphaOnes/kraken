<script setup lang="ts">
import { computed, onBeforeUnmount, shallowRef, watch } from "vue";
import { Play, StopCircle } from "reicon-vue";
import Button from "../../ui/Button.vue";
import CopyButton from "../../ui/CopyButton.vue";
import IconButton from "../../ui/IconButton.vue";
import SessionList from "../../ui/SessionList.vue";
import { useTerminalsStore } from "../terminal/terminals-store";
import { deviceApi, type Device } from "./api";
import DeviceScreen from "./DeviceScreen.vue";
import { useDevicesStore } from "./devices-store";

/** The iOS simulators of the computer, in the right sidebar, with their live screens. */
const { isVisible } = defineProps<{ isVisible: boolean }>();

const store = useDevicesStore();
const terminals = useTerminalsStore();
/** The simulator that the Simulator space shows, if it shows one. */
const shown = computed(() => store.shown);
const busying = shallowRef<{ id: string; what: "start" | "stop" } | null>(null);
const actionProblem = shallowRef("");

const BOOT_TIME = 90_000;
const POLL_TIME = 700;

const devices = computed(() => (store.found?.kind === "devices" ? store.found.devices : []));
const byId = computed(() => new Map(devices.value.map((device) => [device.id, device])));

function busyOf(id: string) {
  const busy = busying.value;
  return busy?.id === id ? (busy.what === "start" ? "Starting…" : "Stopping…") : null;
}

const items = computed(() =>
  devices.value.map((device) => ({
    id: device.id,
    title: device.name,
    detail: busyOf(device.id) ?? (device.isOn ? `${device.system} · On` : device.system),
  })),
);

let generation = 0;

function cancelWork() {
  generation++;
  busying.value = null;
}

function sleep(ms: number) {
  return new Promise((resolve) => window.setTimeout(resolve, ms));
}

function start(device: Device) {
  const run = ++generation;
  busying.value = { id: device.id, what: "start" };
  actionProblem.value = "";
  void (async () => {
    try {
      await deviceApi.start(device.id);
      const until = Date.now() + BOOT_TIME;
      while (true) {
        if (run !== generation) return;
        await sleep(POLL_TIME);
        if (run !== generation) return;
        await store.look();
        if (run !== generation) return;
        if (store.problem) throw new Error(store.problem);
        const current = devices.value.find(({ id }) => id === device.id);
        if (!current) throw new Error("The simulator is no longer in the list.");
        if (current.isOn) {
          if (isVisible && shown.value === null) store.show(current);
          return;
        }
        if (Date.now() >= until) throw new Error("The simulator did not finish starting. Try again.");
      }
    } catch (reason) {
      if (run === generation) actionProblem.value = reason instanceof Error ? reason.message : String(reason);
    } finally {
      if (run === generation) busying.value = null;
    }
  })();
}

function stop(device: Device) {
  const run = ++generation;
  busying.value = { id: device.id, what: "stop" };
  actionProblem.value = "";
  void (async () => {
    try {
      await deviceApi.stop(device.id);
      if (run === generation) await store.look();
    } catch (reason) {
      if (run === generation) actionProblem.value = reason instanceof Error ? reason.message : String(reason);
    } finally {
      if (run === generation) busying.value = null;
    }
  })();
}

function choose(device: Device) {
  if (busying.value) return;
  if (device.isOn) store.show(device);
  else start(device);
}

function select(id: string) {
  const device = byId.value.get(id);
  if (device) choose(device);
}

function act(device: Device) {
  if (device.isOn) stop(device);
  else choose(device);
}

function closeScreen() {
  store.hide();
  void store.look();
}

watch(
  () => isVisible,
  (visible) => {
    if (!visible) {
      cancelWork();
      return;
    }
    actionProblem.value = "";
    void store.look();
  },
  { immediate: true },
);
onBeforeUnmount(cancelWork);
</script>

<template>
  <DeviceScreen
    v-if="shown"
    :key="shown.id"
    class="device"
    :device="shown"
    :is-visible="isVisible"
    @close="closeScreen"
  />
  <div v-else class="all">
    <SessionList
      v-if="store.found?.kind === 'devices'"
      class="items"
      title="Simulator"
      :items="items"
      :active-id="null"
      empty-text="No iOS simulators are installed in Xcode."
      @select="select"
    >
      <template #actions="{ item }">
        <IconButton
          v-if="!busyOf(item.id) && byId.get(item.id)"
          small
          :icon="byId.get(item.id)!.isOn ? StopCircle : Play"
          :label="byId.get(item.id)!.isOn ? `Stop ${item.title}` : `Start ${item.title}`"
          @click="act(byId.get(item.id)!)"
        />
      </template>
    </SessionList>

    <div v-else-if="store.found?.kind === 'noXcode'" class="note">
      <p>Xcode is needed to run iOS simulators.</p>
      <Button :disabled="store.isLoading" @click="store.look()">Check again</Button>
    </div>
    <div v-else-if="store.found?.kind === 'noNode'" class="note">
      <p>Node.js is needed to show the simulators.</p>
      <Button :disabled="store.isLoading" @click="store.look()">Check again</Button>
    </div>
    <div v-else-if="store.found?.kind === 'noHub'" class="note">
      <p>Install the device hub once to show the simulators.</p>
      <p class="command">
        <code>{{ store.found.command }}</code>
        <CopyButton :text="store.found.command" label="Copy the install command" />
      </p>
      <div class="buttons">
        <Button @click="terminals.request(store.found.command)">Install in a terminal</Button>
        <Button :disabled="store.isLoading" @click="store.look()">Check again</Button>
      </div>
    </div>
    <div v-else-if="store.isLoading" class="note">
      <p role="status">Looking for simulators…</p>
    </div>

    <p v-if="store.problem" class="problem" role="alert">{{ store.problem }}</p>
    <p v-else-if="actionProblem" class="problem" role="alert">{{ actionProblem }}</p>
  </div>
</template>

<style scoped>
.all {
  display: flex;
  flex-direction: column;
  height: 100%;
}

.items {
  flex: 0 1 auto;
  min-height: 0;
}

.note {
  display: grid;
  justify-items: start;
  gap: var(--space-3);
  padding: var(--space-2) var(--space-3);
  color: var(--text-secondary);
  font-size: var(--text-small);
}

.note p {
  margin: 0;
}

.command {
  display: flex;
  align-items: flex-start;
  gap: var(--space-2);
  max-width: 100%;
}

.command code {
  flex: 1;
  min-width: 0;
  color: var(--text-primary);
  font: 12px var(--font-mono);
  overflow-wrap: anywhere;
  user-select: text;
}

.buttons {
  display: flex;
  flex-wrap: wrap;
  gap: var(--space-2);
}

.problem {
  margin: 0;
  padding: var(--space-2) var(--space-4) 0;
  color: var(--text-danger);
  font-size: var(--text-small);
}
</style>
