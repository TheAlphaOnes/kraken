<script setup lang="ts">
import { storeToRefs } from "pinia";
import { computed, nextTick, onBeforeUnmount, shallowRef, useTemplateRef, watch } from "vue";
import { Magnifier, X } from "reicon-vue";
import { version } from "../../../package.json";
import { openNotificationSettings, testNotification } from "../../lib/notify";
import { restart as restartApp } from "../../lib/leaving";
import { isMac, shortcutLabel } from "../../lib/platform";
import { APP_SCALES, CHAT_ARCHIVE_AFTER, SUMMARIZE_AT, useSettingsStore } from "../../lib/settings";
import Button from "../../ui/Button.vue";
import ChoiceGroup from "../../ui/ChoiceGroup.vue";
import ConfirmDialog from "../../ui/ConfirmDialog.vue";
import MenuPicker from "../../ui/MenuPicker.vue";
import SettingRow from "../../ui/SettingRow.vue";
import Switch from "../../ui/Switch.vue";
import AddAgent from "../chat/AddAgent.vue";
import AgentSettings from "../chat/AgentSettings.vue";
import ChatStorage from "../chat/ChatStorage.vue";
import { useAgentsStore } from "../chat/agents/agents-store";
import ThemePicker from "../themes/ThemePicker.vue";
import UpdateSettings from "../updates/UpdateSettings.vue";
import VoiceSettings from "../voice/VoiceSettings.vue";
import WebSettings from "../web/WebSettings.vue";
import CatHome from "./CatHome.vue";
import CommitCredit from "./CommitCredit.vue";
import { PAGES, useSettingsPageStore, type PageId } from "./settings-page-store";
import { useHelloStore } from "../hello/hello-store";
import SentReports from "./SentReports.vue";
import { SHORTCUTS, SHORTCUT_GROUPS } from "./shortcuts";
import TextSize from "./TextSize.vue";

const PLACES = [
  { value: "project", label: "Project folder" },
  { value: "worktree", label: "New worktree" },
] as const;

const SCALES = APP_SCALES.map((scale) => ({ value: String(scale), label: `${scale}%` }));
const ARCHIVE_AFTER = CHAT_ARCHIVE_AFTER.map((value) => ({
  value,
  label: value === "never" ? "Never" : `${value} days`,
}));

const SUMMARIZE = SUMMARIZE_AT.map((value) => ({
  value,
  label: value === "agent" ? "Agent decides" : `At ${value}%`,
}));

const ROWS = {
  summarize: {
    title: "Summarize a full memory",
    description:
      "After a reply that leaves the memory this full, the agent summarizes it, so that it need not stop in the middle of its work. The chat stays as it is.",
  },
  scale: { title: "Size", description: "Of everything in the app: text, icons and spaces." },
  animations: {
    title: "Animations",
    description: "Loading and progress always move.",
  },
  cat: {
    title: "Cat",
    description: "It strolls while an agent works, and looks up when one needs you.",
  },
  catPlace: {
    title: "Where it lives",
    description: "Drag it to another place, here or in the app.",
  },
  credits: {
    title: "Credit KrakenCode",
    description: "As co-author of commits and pull requests, in new chats.",
  },
  send: {
    title: "Send messages with",
    description: "The other keys start a new line.",
  },
  place: {
    title: "New chats work in",
    description:
      "In a worktree, chats cannot change each other’s files. A project can have its own choice in its menu.",
  },
  goesOn: {
    title: "Continue after a limit",
    description: "The agent goes on by itself when your plan starts again, while the app is open.",
  },
  architecture: {
    title: "Draw the architecture first",
    description: "Agents plan a change in the drawing “Architecture” first, and keep it in line with the code.",
  },
  simulator: {
    title: "Agents can use the simulator",
    description: "They open an iOS or Android app beside the chat and try it, while you watch.",
  },
  archive: {
    title: "Archive unused chats",
    description: "After this time without activity. Busy and open chats stay, and so does unsaved work.",
  },
  merged: {
    title: "Archive merged chats",
    description: "Only chats with their own worktree, when all of their work is merged.",
  },
  sidebar: {
    title: "Own sidebar size for each chat",
    description: "Each chat remembers how wide its right sidebar is.",
  },
  notifiesOfAnswers: {
    title: "When an agent needs you",
    description: "It has a question or asks for permission, and you are in another app.",
  },
  notifiesOfEnds: {
    title: "When an agent is done",
    description: "Or could not finish, and you are in another app.",
  },
  notifiesWithSound: { title: "Sound", description: "Plays with each notification." },
  testNotification: {
    title: "Test",
    description: `If nothing shows, allow ${import.meta.env.DEV && isMac ? "Terminal (this is a development build)" : "KrakenCode"} in the settings of your computer, and turn off your Focus.`,
  },
  editorFontSize: { title: "Text size", description: "In pixels, for every open file." },
  wrap: { title: "Wrap long lines", description: "Shows a long line on several lines. The file stays as it is." },
  fontSize: { title: "Text size", description: "In pixels, for every terminal." },
  blink: { title: "Blinking cursor", description: "A program can still turn blinking off." },
  copy: { title: "Copy on select", description: "Puts selected text on the clipboard at once." },
  ctrl: {
    title: "Copy and paste with Ctrl+C and Ctrl+V",
    description: "Without selected text, Ctrl+C still stops the program.",
  },
  hello: { title: "Google account", description: "So that we know who uses KrakenCode. We get your name and email." },
  splash: { title: "Splash screen", description: "Shows the animated kraken while the app opens." },
  sendUsage: {
    title: "Send usage data",
    description: "That the app opens and which views you open. Never your code, chats or projects.",
  },
  sendCrashReports: {
    title: "Send crash reports",
    description: "What broke the app, with the message and where it happened, so I can fix it.",
  },
  sendPerformanceReports: {
    title: "Send performance reports",
    description: "Memory, processor and freezes every ten minutes. Numbers only, never what you do.",
  },
};

const SEND_KEYS = [
  { value: "enter", label: "Enter" },
  { value: "modEnter", label: shortcutLabel("Enter") },
] as const;

const settings = useSettingsStore();
const hello = useHelloStore();
const agents = useAgentsStore();
const query = shallowRef("");
const confirmingReset = shallowRef(false);

/** The picker has text for its values. */
const scale = computed({
  get: () => String(settings.appScale),
  set: (value) => (settings.appScale = APP_SCALES.find((one) => String(one) === value) ?? settings.appScale),
});

const matches = (...texts: string[]) => texts.join(" ").toLowerCase().includes(query.value.trim().toLowerCase());

const showsRow = (id: keyof typeof ROWS, section: string) => matches(section, ROWS[id].title, ROWS[id].description);

const shown = computed(() => ({
  theme: matches("Appearance", "Theme", "Colors"),
  scale: showsRow("scale", "Appearance Zoom Scale"),
  motion: matches("Motion", "Animations", "Snappy"),
  cat: showsRow("cat", "Pet Neko"),
  agents: matches("Agents", "ACP", ...agents.all.map(({ name }) => name)),
  credits: showsRow("credits", "Commits"),
  send: showsRow("send", "Chat"),
  place: showsRow("place", "Chat"),
  architecture: showsRow("architecture", "Chat"),
  simulator: showsRow("simulator", "Chat Simulator iOS Xcode Android Emulator"),
  goesOn: showsRow("goesOn", "Chat"),
  summarize: showsRow("summarize", "Chat Compact Context Auto compaction"),
  sidebar: showsRow("sidebar", "Chat Session Width"),
  archive: showsRow("archive", "Chat Session"),
  merged: showsRow("merged", "Chat Session GitHub Worktree"),
  storage: matches("Chat storage", "Free up space from old chats", "Disk", "Size", "Delete output"),
  notifiesOfAnswers: showsRow("notifiesOfAnswers", "Notifications"),
  notifiesOfEnds: showsRow("notifiesOfEnds", "Notifications"),
  notifiesWithSound: showsRow("notifiesWithSound", "Notifications"),
  testNotification: showsRow("testNotification", "Notifications"),
  editorFontSize: showsRow("editorFontSize", "Editor"),
  wrap: showsRow("wrap", "Editor"),
  fontSize: showsRow("fontSize", "Terminal"),
  blink: showsRow("blink", "Terminal"),
  copy: showsRow("copy", "Terminal"),
  ctrl: !isMac && showsRow("ctrl", "Terminal"),
  web: matches("Web", "Browser", "Search engine", "New page", "Clear cookies, logins and cache", "Home", "Profiles"),
  voice: matches(
    "Voice",
    "Speak",
    "Microphone",
    "Dictation",
    "Dictionary",
    "Sarvam key",
    "Clean up",
    "Language",
    "Scratchpad",
  ),
  restart: matches("App", "Restart", "Boot"),
  splash: showsRow("splash", "App"),
  hello: (hello.canSignIn || hello.person !== null) && showsRow("hello", "App Sign in Sign out"),
  updates: matches("App", "Updates", "Newer version", "What is new", "Download", "Release"),
  sendUsage: showsRow("sendUsage", "Improve KrakenCode Reports Telemetry Privacy"),
  sendCrashReports: showsRow("sendCrashReports", "Improve KrakenCode Reports Crash Breaking"),
  sendPerformanceReports: showsRow("sendPerformanceReports", "Improve KrakenCode Reports Performance"),
}));
const shortcuts = computed(() => SHORTCUTS.filter(({ action, keys }) => matches("Keyboard shortcuts", action, keys)));
const shortcutGroups = computed(() =>
  SHORTCUT_GROUPS.map((title) => ({ title, shortcuts: shortcuts.value.filter(({ group }) => group === title) })).filter(
    ({ shortcuts }) => shortcuts.length > 0,
  ),
);
const showsTerminal = computed(() => shown.value.fontSize || shown.value.blink || shown.value.copy || shown.value.ctrl);
const showsEditor = computed(() => shown.value.editorFontSize || shown.value.wrap);
const { page } = storeToRefs(useSettingsPageStore());
const isSearching = computed(() => query.value.trim() !== "");
/** A search looks in all pages, so their groups then stand below each other. */
const on = (id: PageId) => isSearching.value || page.value === id;

/** What each page has of a search. */
const has = computed<Record<PageId, boolean>>(() => {
  const { value: is } = shown;
  return {
    general:
      is.updates ||
      is.hello ||
      is.splash ||
      is.restart ||
      is.credits ||
      is.sendUsage ||
      is.sendCrashReports ||
      is.sendPerformanceReports,
    look: is.theme || is.scale || is.motion || is.cat,
    agents: is.agents || is.architecture || is.simulator || is.goesOn || is.summarize,
    chats: is.send || is.place || is.sidebar || is.archive || is.merged || is.storage,
    notifications: showsNotifications.value,
    voice: is.voice,
    editor: showsEditor.value || showsTerminal.value,
    web: is.web,
    keys: shortcuts.value.length > 0,
  };
});

const scroller = useTemplateRef<HTMLElement>("scroller");
function goTo(id: PageId) {
  query.value = "";
  page.value = id;
}
watch(page, () => scroller.value?.scrollTo({ top: 0 }));

/** The arrows go through the pages, as in any list beside a page. */
function moveByKey(event: KeyboardEvent) {
  const step = ["ArrowDown", "ArrowRight"].includes(event.key)
    ? 1
    : ["ArrowUp", "ArrowLeft"].includes(event.key)
      ? -1
      : 0;
  if (!step) return;
  event.preventDefault();
  const at = PAGES.findIndex(({ id }) => id === page.value);
  goTo(PAGES[(at + step + PAGES.length) % PAGES.length].id);
  const buttons = (event.currentTarget as HTMLElement).querySelectorAll("button");
  buttons[(at + step + PAGES.length) % PAGES.length].focus();
}

const isEmpty = computed(() => !Object.values(shown.value).some(Boolean) && shortcuts.value.length === 0);

const showsNotifications = computed(
  () =>
    shown.value.notifiesOfAnswers ||
    shown.value.notifiesOfEnds ||
    shown.value.notifiesWithSound ||
    shown.value.testNotification,
);
const testProblem = shallowRef("");
async function sendTest() {
  testProblem.value = "";
  await testNotification().catch((reason) => (testProblem.value = `The system refused it: ${reason}`));
}

async function openSystemSettings() {
  testProblem.value = "";
  await openNotificationSettings().catch((reason) => (testProblem.value = String(reason)));
}

/** The button is where the user left, so the page scrolls back to it. */
const agentSettings = useTemplateRef("agentSettings");
const { isAdding: isAddingAgent } = storeToRefs(agents);
onBeforeUnmount(() => (isAddingAgent.value = false));

async function closeAddAgent() {
  isAddingAgent.value = false;
  await nextTick();
  agentSettings.value?.focusAdd();
}

function reset() {
  settings.reset();
  confirmingReset.value = false;
}

function restart() {
  // In dev the webview reloads; the built app starts again from scratch.
  if (import.meta.env.DEV) {
    sessionStorage.removeItem("kraken-splash-at");
    window.location.reload();
    return;
  }
  void restartApp();
}
</script>

<template>
  <AddAgent v-if="isAddingAgent" @close="closeAddAgent" />
  <div v-show="!isAddingAgent" class="room" data-glide="center">
    <div class="layout">
      <aside class="side">
        <h1 class="heading">Settings</h1>
        <label class="search">
          <Magnifier :size="14" aria-hidden="true" />
          <input
            v-model="query"
            class="search-field"
            type="text"
            placeholder="Search"
            aria-label="Search settings"
            autocomplete="off"
            spellcheck="false"
            @keydown.esc="query = ''"
          />
          <button v-if="query" type="button" class="clear" aria-label="Clear search" @click="query = ''">
            <X :size="12" aria-hidden="true" />
          </button>
        </label>
        <nav class="pages" aria-label="Pages of the settings" @keydown="moveByKey">
          <button
            v-for="one in PAGES"
            :key="one.id"
            type="button"
            class="page-link"
            :class="{ current: !isSearching && page === one.id, without: isSearching && !has[one.id] }"
            :aria-current="!isSearching && page === one.id ? 'page' : undefined"
            @click="goTo(one.id)"
          >
            <component :is="one.icon" :size="16" aria-hidden="true" />
            <span>{{ one.label }}</span>
          </button>
        </nav>
        <span class="version">Version {{ version }}</span>
      </aside>

      <div ref="scroller" class="scroll">
        <!-- A new one for each page, so that it comes in with a movement. -->
        <div :key="isSearching ? 'search' : page" class="content">
          <section
            v-if="on('general') && (shown.updates || shown.hello || shown.splash || shown.restart)"
            class="section"
          >
            <h2 class="section-title">App</h2>
            <div class="card">
              <UpdateSettings v-if="shown.updates" />
              <SettingRow
                v-if="shown.hello"
                :title="ROWS.hello.title"
                :description="hello.problem || (hello.person ? hello.person.email : ROWS.hello.description)"
              >
                <Button v-if="hello.person" @click="hello.signOut()">Sign out</Button>
                <Button v-else-if="hello.isSigningIn" @click="hello.cancel()">Cancel</Button>
                <Button v-else @click="hello.signIn()">Sign in</Button>
              </SettingRow>
              <SettingRow v-if="shown.splash" v-bind="ROWS.splash">
                <Switch v-model="settings.splash" :aria-label="ROWS.splash.title" />
              </SettingRow>
              <SettingRow
                v-if="shown.restart"
                title="Restart KrakenCode"
                description="Closes the app and opens it again."
              >
                <Button @click="restart">Restart</Button>
              </SettingRow>
            </div>
          </section>

          <section
            v-if="on('general') && (shown.sendUsage || shown.sendCrashReports || shown.sendPerformanceReports)"
            class="section"
          >
            <h2 class="section-title">Improve KrakenCode</h2>
            <div class="card">
              <SettingRow v-if="shown.sendUsage" v-bind="ROWS.sendUsage">
                <Switch v-model="settings.sendUsage" :aria-label="ROWS.sendUsage.title" />
              </SettingRow>
              <SettingRow v-if="shown.sendCrashReports" v-bind="ROWS.sendCrashReports">
                <Switch v-model="settings.sendCrashReports" :aria-label="ROWS.sendCrashReports.title" />
              </SettingRow>
              <SettingRow v-if="shown.sendPerformanceReports" v-bind="ROWS.sendPerformanceReports">
                <Switch v-model="settings.sendPerformanceReports" :aria-label="ROWS.sendPerformanceReports.title" />
              </SettingRow>
              <SentReports />
            </div>
          </section>

          <section v-if="on('general') && shown.credits" class="section">
            <h2 class="section-title">Commits</h2>
            <div class="card">
              <SettingRow v-if="shown.credits" v-bind="ROWS.credits">
                <Switch v-model="settings.creditsKraken" :aria-label="ROWS.credits.title" />
              </SettingRow>
              <CommitCredit :is-credited="settings.creditsKraken" />
            </div>
          </section>

          <section v-if="on('look') && shown.theme" class="section">
            <h2 class="section-title">Theme</h2>
            <div class="plain">
              <ThemePicker />
            </div>
          </section>

          <section v-if="on('look') && (shown.scale || shown.motion)" class="section">
            <h2 class="section-title">Size and movement</h2>
            <div class="card">
              <SettingRow
                v-if="shown.scale"
                :title="ROWS.scale.title"
                :description="settings.scaleProblem || ROWS.scale.description"
              >
                <MenuPicker v-model="scale" :options="SCALES" :label="ROWS.scale.title" />
              </SettingRow>
              <SettingRow v-if="shown.motion" v-bind="ROWS.animations">
                <Switch v-model="settings.animations" :aria-label="ROWS.animations.title" />
              </SettingRow>
            </div>
          </section>

          <section v-if="on('look') && shown.cat" class="section">
            <h2 class="section-title">Cat</h2>
            <div class="card">
              <SettingRow v-if="shown.cat" v-bind="ROWS.cat">
                <Switch v-model="settings.cat" :aria-label="ROWS.cat.title" />
              </SettingRow>
              <template v-if="settings.cat">
                <SettingRow v-bind="ROWS.catPlace" />
                <CatHome />
              </template>
            </div>
          </section>

          <section v-if="on('agents') && shown.agents" class="section">
            <h2 class="section-title">Your agents</h2>
            <div class="plain">
              <AgentSettings ref="agentSettings" @add="isAddingAgent = true" />
            </div>
          </section>

          <section
            v-if="on('agents') && (shown.architecture || shown.simulator || shown.goesOn || shown.summarize)"
            class="section"
          >
            <h2 class="section-title">How they work</h2>
            <div class="card">
              <SettingRow v-if="shown.architecture" v-bind="ROWS.architecture">
                <Switch v-model="settings.drawsArchitectureFirst" :aria-label="ROWS.architecture.title" />
              </SettingRow>
              <SettingRow v-if="shown.simulator" v-bind="ROWS.simulator">
                <Switch v-model="settings.agentsUseSimulator" :aria-label="ROWS.simulator.title" />
              </SettingRow>
              <SettingRow v-if="shown.goesOn" v-bind="ROWS.goesOn">
                <Switch v-model="settings.goesOnAfterLimits" :aria-label="ROWS.goesOn.title" />
              </SettingRow>
              <SettingRow v-if="shown.summarize" v-bind="ROWS.summarize">
                <MenuPicker v-model="settings.summarizesAt" :options="SUMMARIZE" :label="ROWS.summarize.title" />
              </SettingRow>
            </div>
          </section>

          <section v-if="on('chats') && (shown.send || shown.place || shown.sidebar)" class="section">
            <h2 class="section-title">Chats</h2>
            <div class="card">
              <SettingRow v-if="shown.send" v-bind="ROWS.send">
                <ChoiceGroup v-model="settings.chatSendKey" :options="SEND_KEYS" :label="ROWS.send.title" />
              </SettingRow>
              <SettingRow v-if="shown.place" v-bind="ROWS.place">
                <ChoiceGroup v-model="settings.chatPlace" :options="PLACES" :label="ROWS.place.title" />
              </SettingRow>
              <SettingRow v-if="shown.sidebar" v-bind="ROWS.sidebar">
                <Switch v-model="settings.sizesSidebarPerChat" :aria-label="ROWS.sidebar.title" />
              </SettingRow>
            </div>
          </section>

          <section v-if="on('chats') && (shown.archive || shown.merged)" class="section">
            <h2 class="section-title">Archive</h2>
            <div class="card">
              <SettingRow v-if="shown.archive" v-bind="ROWS.archive">
                <MenuPicker
                  v-model="settings.archivesChatsAfter"
                  :options="ARCHIVE_AFTER"
                  :label="ROWS.archive.title"
                />
              </SettingRow>
              <SettingRow v-if="shown.merged" v-bind="ROWS.merged">
                <Switch v-model="settings.archivesMergedChats" :aria-label="ROWS.merged.title" />
              </SettingRow>
            </div>
          </section>

          <section v-if="on('chats') && shown.storage" class="section">
            <h2 class="section-title">Storage</h2>
            <div class="card">
              <ChatStorage />
            </div>
          </section>

          <section v-if="on('notifications') && showsNotifications" class="section">
            <h2 class="section-title">Notifications</h2>
            <div class="card">
              <SettingRow v-if="shown.notifiesOfAnswers" v-bind="ROWS.notifiesOfAnswers">
                <Switch v-model="settings.notifiesOfAnswers" :aria-label="ROWS.notifiesOfAnswers.title" />
              </SettingRow>
              <SettingRow v-if="shown.notifiesOfEnds" v-bind="ROWS.notifiesOfEnds">
                <Switch v-model="settings.notifiesOfEnds" :aria-label="ROWS.notifiesOfEnds.title" />
              </SettingRow>
              <SettingRow v-if="shown.notifiesWithSound" v-bind="ROWS.notifiesWithSound">
                <Switch v-model="settings.notifiesWithSound" :aria-label="ROWS.notifiesWithSound.title" />
              </SettingRow>
              <SettingRow
                v-if="shown.testNotification"
                :title="ROWS.testNotification.title"
                :description="testProblem || ROWS.testNotification.description"
              >
                <div class="test">
                  <Button @click="openSystemSettings">Open settings</Button>
                  <Button @click="sendTest">Send a test</Button>
                </div>
              </SettingRow>
            </div>
          </section>

          <section v-if="on('voice') && shown.voice" class="section">
            <h2 class="section-title">Voice</h2>
            <div class="card">
              <VoiceSettings />
            </div>
          </section>

          <section v-if="on('editor') && showsEditor" class="section">
            <h2 class="section-title">Editor</h2>
            <div class="card">
              <SettingRow v-if="shown.editorFontSize" v-bind="ROWS.editorFontSize">
                <TextSize v-model="settings.editorFontSize" />
              </SettingRow>
              <SettingRow v-if="shown.wrap" v-bind="ROWS.wrap">
                <Switch v-model="settings.editorWrapsLines" :aria-label="ROWS.wrap.title" />
              </SettingRow>
            </div>
          </section>

          <section v-if="on('editor') && showsTerminal" class="section">
            <h2 class="section-title">Terminal</h2>
            <div class="card">
              <SettingRow v-if="shown.fontSize" v-bind="ROWS.fontSize">
                <TextSize v-model="settings.terminalFontSize" />
              </SettingRow>
              <SettingRow v-if="shown.blink" v-bind="ROWS.blink">
                <Switch v-model="settings.terminalCursorBlinks" :aria-label="ROWS.blink.title" />
              </SettingRow>
              <SettingRow v-if="shown.copy" v-bind="ROWS.copy">
                <Switch v-model="settings.terminalCopiesOnSelect" :aria-label="ROWS.copy.title" />
              </SettingRow>
              <SettingRow v-if="shown.ctrl" v-bind="ROWS.ctrl">
                <Switch v-model="settings.terminalCopiesWithCtrl" :aria-label="ROWS.ctrl.title" />
              </SettingRow>
            </div>
          </section>

          <section v-if="on('web') && shown.web" class="section">
            <h2 class="section-title">Web</h2>
            <div class="card">
              <WebSettings />
            </div>
          </section>

          <template v-if="on('keys')">
            <section v-for="group in shortcutGroups" :key="group.title" class="section">
              <h2 class="section-title">{{ isSearching ? `Shortcuts: ${group.title.toLowerCase()}` : group.title }}</h2>
              <div class="card compact">
                <SettingRow v-for="shortcut in group.shortcuts" :key="shortcut.action" :title="shortcut.action">
                  <kbd class="keys">{{ shortcut.keys }}</kbd>
                </SettingRow>
              </div>
            </section>
          </template>

          <div v-if="isEmpty" class="empty">
            <p>No setting matches “{{ query.trim() }}”.</p>
            <Button @click="query = ''">Clear search</Button>
          </div>
          <button
            v-else-if="page === 'general' && !isSearching"
            type="button"
            class="reset"
            @click="confirmingReset = true"
          >
            Reset all settings
          </button>
        </div>
      </div>
    </div>
    <ConfirmDialog
      v-if="confirmingReset"
      title="Reset all settings?"
      confirm-label="Reset all"
      is-danger
      @confirm="reset"
      @cancel="confirmingReset = false"
    >
      Every setting on this page goes back to its first value. Your own themes and your dictionary stay.
    </ConfirmDialog>
  </div>
</template>

<style scoped>
.room {
  height: 100%;
  container: settings / inline-size;
}

.layout {
  display: grid;
  grid-template-columns: 184px minmax(0, 1fr);
  gap: var(--space-6);
  max-width: 920px;
  height: 100%;
  margin-inline: auto;
  padding-left: var(--space-4);
}

.side {
  display: flex;
  flex-direction: column;
  gap: var(--space-3);
  min-height: 0;
  padding: var(--space-6) 0 calc(var(--bottom-bar-clearance) + var(--space-2));
}

.heading {
  margin: 0 0 0 var(--space-2);
  font-size: 20px;
  font-weight: 600;
  letter-spacing: -0.02em;
}

.search {
  display: flex;
  flex: none;
  align-items: center;
  gap: var(--space-2);
  height: var(--control-size);
  padding-inline: var(--space-2);
  border-radius: var(--radius-medium);
  background: var(--bg-hover);
  color: var(--text-tertiary);
  transition: background-color var(--duration-fast) var(--ease-out);
}

.search:focus-within {
  background: var(--bg-selected);
}

.search-field {
  flex: 1;
  min-width: 0;
  padding: 0;
  border: 0;
  outline: none;
  background: none;
  color: var(--text-primary);
  font: inherit;
  font-size: var(--text-small);
}

.search-field::placeholder {
  color: var(--text-tertiary);
}

.clear {
  display: grid;
  place-items: center;
  width: 20px;
  height: 20px;
  padding: 0;
  border: 0;
  border-radius: var(--radius-small);
  background: none;
  color: inherit;
}

.clear:hover {
  color: var(--text-primary);
}

.pages {
  display: grid;
  gap: 2px;
  min-height: 0;
  overflow-y: auto;
}

.page-link {
  display: flex;
  align-items: center;
  gap: var(--space-2);
  height: var(--control-size);
  padding-inline: var(--space-2);
  border: 0;
  border-radius: var(--radius-medium);
  background: none;
  color: var(--text-secondary);
  font: inherit;
  font-size: var(--text-small);
  text-align: left;
  white-space: nowrap;
  transition:
    background-color var(--duration-fast) var(--ease-out),
    color var(--duration-fast) var(--ease-out),
    opacity var(--duration-fast) var(--ease-out);
}

.page-link > svg {
  flex: none;
  color: var(--text-tertiary);
}

.page-link:hover {
  background: var(--bg-hover);
  color: var(--text-primary);
}

.page-link.current {
  background: var(--bg-selected);
  color: var(--text-primary);
}

.page-link.current > svg {
  color: var(--text-primary);
}

.without {
  opacity: 0.4;
}

.version {
  margin: auto 0 0 var(--space-2);
  color: var(--text-tertiary);
  font-size: 12px;
  font-variant-numeric: tabular-nums;
}

.scroll {
  min-width: 0;
  overflow-y: auto;
}

.content {
  display: grid;
  gap: var(--space-6);
  padding: var(--space-6) var(--space-4) calc(var(--bottom-bar-clearance) + var(--space-4)) 0;
  animation: come 220ms var(--ease-out);
}

@keyframes come {
  from {
    opacity: 0;
    transform: translateY(6px);
  }
}

.section {
  min-width: 0;
}

/* In line with the heading of the settings, and with the words in the card below it. */
.section-title {
  margin: 0 0 var(--space-2) var(--space-3);
  color: var(--text-secondary);
  font-size: 12px;
  font-weight: 600;
  line-height: 24px;
}

.card {
  padding: var(--space-1) var(--space-3);
  border-radius: var(--radius-large);
  background: var(--bg-hover);
}

.card :deep(.row) {
  padding-block: 10px;
}

/* A profile of the web has its icon before its row. */
.card :deep(:not(.icon) + .row) {
  border-top: 1px solid var(--border-default);
}

.compact :deep(.row) {
  min-height: 34px;
  padding-block: 0;
}

.keys {
  color: var(--text-secondary);
  font: inherit;
  letter-spacing: 0.04em;
  white-space: nowrap;
}

.reset {
  justify-self: start;
  margin-left: var(--space-3);
  padding: var(--space-1) 0;
  border: 0;
  border-radius: var(--radius-small);
  background: none;
  color: var(--text-tertiary);
  font-size: 12px;
}

.reset:hover {
  color: var(--text-danger);
}

.empty {
  display: grid;
  justify-items: center;
  gap: var(--space-3);
  padding-block: 64px;
  color: var(--text-secondary);
  font-size: var(--text-small);
}

.empty p {
  margin: 0;
}

.test {
  display: flex;
  gap: var(--space-2);
}

/* With both sidebars open there is no room beside the page, so the list of pages lies above it. */
@container settings (max-width: 600px) {
  .layout {
    grid-template: auto minmax(0, 1fr) / minmax(0, 1fr);
    gap: 0;
    padding-inline: var(--space-4) 0;
  }

  .side {
    padding: var(--space-4) var(--space-4) var(--space-2) 0;
  }

  .pages {
    display: flex;
    overflow: auto hidden;
    scrollbar-width: none;
  }

  .page-link {
    flex: none;
  }

  .version {
    display: none;
  }

  .content {
    padding-top: var(--space-2);
  }
}
</style>
