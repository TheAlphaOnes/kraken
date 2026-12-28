<script setup lang="ts">
import { computed, onBeforeUnmount, onMounted, shallowRef } from "vue";
import { isWindows } from "../../lib/platform";
import Button from "../../ui/Button.vue";
import CopyButton from "../../ui/CopyButton.vue";
import ExternalLink from "../../ui/markdown/ExternalLink.vue";
import { quotePaths } from "../terminal/shell-quote";
import { useTerminalsStore } from "../terminal/terminals-store";
import { machineApi } from "./api";
import { useMachinesStore } from "./machines-store";

/** Pairs another computer: over SSH, or with a code that it shows. */
const emit = defineEmits<{ added: [name: string] }>();

const machines = useMachinesStore();
const terminals = useTerminalsStore();

const INSTALL = "curl -fsSL https://raw.githubusercontent.com/TheAlphaOnes/hop/master/install.sh | sh";
const SHARE = "hop share --direct --mode full";

const server = shallowRef("");
const code = shallowRef("");
const name = shallowRef("");
const problem = shallowRef("");
const isAdding = shallowRef(false);

/** A name from the SSH settings also works, and an option does not. */
const isServer = computed(() => /^[^\s-]\S*$/.test(server.value.trim()));

/** SSH can ask for a password or whether the server is the right one, and only the user can answer. */
function connect() {
  if (isServer.value) terminals.request(`hop add --mode full ${quotePaths([server.value.trim()])}`);
}

async function add() {
  if (isAdding.value || !code.value.trim()) return;
  isAdding.value = true;
  problem.value = "";
  const known = new Set(machines.machines.map(({ name }) => name));
  try {
    await machineApi.add(code.value, name.value);
    code.value = "";
    await machines.load();
    emit("added", machines.machines.find(({ name }) => !known.has(name))?.name ?? "");
  } catch (reason) {
    problem.value = String(reason);
  } finally {
    isAdding.value = false;
  }
}

const load = () => void machines.load();
onMounted(() => {
  load();
  window.addEventListener("focus", load);
});
onBeforeUnmount(() => window.removeEventListener("focus", load));
</script>

<template>
  <div>
    <section v-if="machines.isInstalled === false" class="part">
      <h2 class="title">First, get hop</h2>
      <p class="note">
        A free program that connects your own computers directly and encrypted, without an account or a server between
        them.
      </p>
      <div class="line">
        <ExternalLink v-if="isWindows" href="https://github.com/TheAlphaOnes/hop#install"
          >How to install it</ExternalLink
        >
        <Button v-else variant="primary" @click="terminals.request(INSTALL)">Install in a terminal</Button>
      </div>
    </section>

    <template v-else>
      <form class="part" @submit.prevent="connect">
        <h2 class="title">A server that you reach with SSH</h2>
        <p class="note">Opens a terminal with the command. It installs hop on the server and pairs it.</p>
        <div class="line">
          <input
            v-model="server"
            class="field code"
            type="text"
            placeholder="user@server"
            aria-label="SSH login"
            autocomplete="off"
            autocapitalize="off"
            spellcheck="false"
          />
          <Button type="submit" :disabled="!isServer">Continue in a terminal</Button>
        </div>
      </form>

      <form class="part" @submit.prevent="add">
        <h2 class="title">Any other computer</h2>
        <p class="note">Run these two there: one gets hop, the other shows a code. Then paste the code here.</p>
        <div v-for="command in [INSTALL, SHARE]" :key="command" class="line">
          <code class="command">{{ command }}</code>
          <CopyButton :text="command" label="Copy the command" />
        </div>
        <p class="note">
          On Windows,
          <ExternalLink href="https://github.com/TheAlphaOnes/hop#install">install it another way</ExternalLink>.
        </p>
        <div class="line">
          <input
            v-model="code"
            class="field code"
            type="password"
            placeholder="hop_…"
            aria-label="Code from the other computer"
            autocomplete="off"
            autocapitalize="off"
            spellcheck="false"
          />
          <input
            v-model="name"
            class="field name"
            type="text"
            maxlength="40"
            placeholder="Name (optional)"
            aria-label="Name for the machine"
            autocomplete="off"
            spellcheck="false"
          />
          <Button type="submit" :disabled="!code.trim() || isAdding">{{ isAdding ? "Adding…" : "Add" }}</Button>
        </div>
        <p v-if="problem" class="problem" role="alert">{{ problem }}</p>
        <p v-else class="note">The code works once, for ten minutes. Treat it like a password.</p>
      </form>

      <p class="part note">
        Agents get full access there: they can do all that your user can do on that computer. They use its own programs
        and logins.
      </p>
    </template>
  </div>
</template>

<style scoped src="./machine-page.css"></style>
<style scoped>
.name {
  flex: 0 1 180px;
}
</style>
