import { defineStore } from "pinia";
import { reactive, shallowRef, toRefs, watch } from "vue";
import { applyZoom } from "./app-zoom";
import { isWindows } from "./platform";

/** Keeps the name too, so it can be shown before the models are listed. */
export interface ChosenModel {
  id: string;
  name: string;
  detail?: string;
  /** How much it thinks. Missing is the default of the model. */
  effort?: string;
}

export const SEARCH_ENGINES = ["duckduckgo", "google", "bing", "brave"] as const;
export type SearchEngine = (typeof SEARCH_ENGINES)[number];

export const CAT_PLACES = ["message", "title", "bar", "tabs", "name", "sessions", "left", "right"] as const;
export type CatPlace = (typeof CAT_PLACES)[number];

/** The size of the whole app, in percent. */
export const APP_SCALES = [80, 90, 100, 110, 125, 150] as const;
export type AppScale = (typeof APP_SCALES)[number];

/** Where the agent of a chat works: the folder of the project, or a worktree that only this chat gets. */
export type Place = "project" | "worktree";

/** After so many days without activity, or never. */
export const CHAT_SPACE_AFTER = ["never", "7", "30", "90"] as const;
export const CHAT_ARCHIVE_AFTER = ["never", "3", "7", "14", "30"] as const;

/** How full the memory of an agent is after a reply, in percent, before the app has it summarized. */
export const SUMMARIZE_AT = ["agent", "60", "70", "80", "90"] as const;

export const VOICE_WRITES = ["spoken", "english", "mixed", "latin"] as const;
export const VOICE_CLEANS = ["none", "light", "clean"] as const;

/** How the app writes what the user says. Rust reads the same names. */
export interface VoiceSettings {
  /** Such as `hi-IN`, or `auto`. */
  language: string;
  writes: (typeof VOICE_WRITES)[number];
  /** Leaves out “um”, repeated words and false starts. */
  cleans: (typeof VOICE_CLEANS)[number];
  /** The user's dictionary: names and words that are written this way. The newest first. */
  words: string[];
}

export interface Settings {
  appScale: AppScale;
  /** CSS pixels. */
  terminalFontSize: number;
  terminalCursorBlinks: boolean;
  terminalCopiesOnSelect: boolean;
  /** Ctrl+C and Ctrl+V copy and paste, without Shift. A Mac has Command for that. */
  terminalCopiesWithCtrl: boolean;
  /** CSS pixels. */
  editorFontSize: number;
  editorWrapsLines: boolean;
  /** Shows Markdown files as a page and not as their text. The last choice of the user. */
  editorRendersMarkdown: boolean;
  /** Which keys send a chat message. The other one starts a new line. */
  chatSendKey: "enter" | "modEnter";
  /** An agent that reached a limit goes on by itself when that starts again. */
  goesOnAfterLimits: boolean;
  /** `agent` leaves it to the agent, which can do it in the middle of its work. */
  summarizesAt: (typeof SUMMARIZE_AT)[number];
  /** Agents draw the architecture before they build, and keep the drawing up to date. */
  drawsArchitectureFirst: boolean;
  /** Agents open, see and control iOS simulators and Android emulators beside the chat. */
  agentsUseSimulator: boolean;
  /** Each chat has a right sidebar of its own width. Off, all have the same. */
  sizesSidebarPerChat: boolean;
  /** From a chat without activity for so long goes what its steps printed and what its agent thought. */
  freesChatsAfter: (typeof CHAT_SPACE_AFTER)[number];
  /** A chat without activity for so long goes into the archive. */
  archivesChatsAfter: (typeof CHAT_ARCHIVE_AFTER)[number];
  /** So does one in a worktree, when the pull request of its branch is merged. */
  archivesMergedChats: boolean;
  /** Where new chats work. */
  chatPlace: Place;
  /** The same for single projects, by their path. */
  projectPlaces: Record<string, Place>;
  /** The ids of the agents of the app that the user wants to see. Those that they added always show. */
  keptAgents: string[];
  /** The agent of a new chat. One that is not shown is the first agent. Each chat keeps its own. */
  chatAgent: string;
  /** The model of a new chat, by the id of the agent. */
  chatModels: Record<string, ChosenModel>;
  /** The id of the permission mode of a new chat, by the id of the agent. */
  chatModes: Record<string, string>;
  /** The ids of the models to show first, by the id of the agent. */
  starredModels: Record<string, string[]>;
  /** Tells when an agent needs an answer, while another app is in front. */
  notifiesOfAnswers: boolean;
  /** Tells when an agent is done or could not finish. */
  notifiesOfEnds: boolean;
  notifiesWithSound: boolean;
  /** Names KrakenCode in the commits and pull requests that the agents write. */
  creditsKraken: boolean;
  /** The button for a commit also pushes. The last choice of the user. */
  pushesCommits: boolean;
  /** Where the words go that are typed as an address in the Web view. */
  webSearch: SearchEngine;
  /** The address that a new page of the Web view opens. Empty is an empty page. */
  webHome: string;
  voice: VoiceSettings;
  /** The name of a theme. One that does not exist shows the first theme. */
  theme: string;
  /** Off makes every movement happen at once, except what shows that work goes on. */
  animations: boolean;
  /** Asks GitHub now and then for a newer version of the app. */
  looksForUpdates: boolean;
  /** Sends breaking reports to the website, so the app can get better. Never code, chats or projects. */
  sendCrashReports: boolean;
  /** Sends memory, processor and freeze measurements every ten minutes. */
  sendPerformanceReports: boolean;
  /** Sends basic usage: that the app opened and which views opened. */
  sendUsage: boolean;
  /** The version that the user does not want to hear about. */
  skippedUpdate: string;
  /** Shows the animated kraken while the app opens. */
  splash: boolean;
  /** A cat lives in the app. */
  cat: boolean;
  /** Where it lives. The user can also carry it there. */
  catPlace: CatPlace;
}

/** For the terminal and the editor. */
export const FONT_SIZE = { min: 9, max: 28 } as const;

const DEFAULTS: Settings = {
  appScale: 100,
  terminalFontSize: 13,
  terminalCursorBlinks: true,
  terminalCopiesOnSelect: false,
  terminalCopiesWithCtrl: isWindows,
  editorFontSize: 13,
  editorWrapsLines: false,
  editorRendersMarkdown: false,
  chatSendKey: "enter",
  goesOnAfterLimits: true,
  summarizesAt: "80",
  drawsArchitectureFirst: true,
  agentsUseSimulator: true,
  sizesSidebarPerChat: true,
  freesChatsAfter: "never",
  archivesChatsAfter: "14",
  archivesMergedChats: true,
  chatPlace: "project",
  projectPlaces: {},
  keptAgents: ["claude", "codex", "opencode"],
  chatAgent: "claude",
  chatModels: {},
  chatModes: {},
  starredModels: {},
  notifiesOfAnswers: true,
  notifiesOfEnds: true,
  notifiesWithSound: true,
  creditsKraken: true,
  pushesCommits: false,
  webSearch: "duckduckgo",
  webHome: "",
  voice: { language: "auto", writes: "spoken", cleans: "clean", words: [] },
  theme: "Kraken",
  animations: true,
  looksForUpdates: true,
  sendCrashReports: true,
  sendPerformanceReports: true,
  sendUsage: true,
  skippedUpdate: "",
  splash: true,
  cat: true,
  catPlace: "message",
};

const STORAGE_KEY = "kraken.settings";

function load(): Settings {
  let saved: Partial<Record<keyof Settings, unknown>> = {};
  try {
    saved = JSON.parse(localStorage.getItem(STORAGE_KEY) ?? "{}") ?? {};
  } catch {
    // Damaged preferences fall back to the defaults.
  }
  // It was one setting for both.
  const before = (saved as { notifies?: unknown }).notifies;
  return {
    appScale: APP_SCALES.find((scale) => scale === saved.appScale) ?? DEFAULTS.appScale,
    terminalFontSize: asFontSize(saved.terminalFontSize),
    terminalCursorBlinks: asBoolean(saved.terminalCursorBlinks, DEFAULTS.terminalCursorBlinks),
    terminalCopiesOnSelect: asBoolean(saved.terminalCopiesOnSelect, DEFAULTS.terminalCopiesOnSelect),
    terminalCopiesWithCtrl: asBoolean(saved.terminalCopiesWithCtrl, DEFAULTS.terminalCopiesWithCtrl),
    editorFontSize: asFontSize(saved.editorFontSize),
    editorWrapsLines: asBoolean(saved.editorWrapsLines, DEFAULTS.editorWrapsLines),
    editorRendersMarkdown: asBoolean(saved.editorRendersMarkdown, DEFAULTS.editorRendersMarkdown),
    chatSendKey: saved.chatSendKey === "modEnter" ? "modEnter" : DEFAULTS.chatSendKey,
    goesOnAfterLimits: asBoolean(saved.goesOnAfterLimits, DEFAULTS.goesOnAfterLimits),
    summarizesAt: SUMMARIZE_AT.find((one) => one === saved.summarizesAt) ?? DEFAULTS.summarizesAt,
    drawsArchitectureFirst: asBoolean(saved.drawsArchitectureFirst, DEFAULTS.drawsArchitectureFirst),
    agentsUseSimulator: asBoolean(saved.agentsUseSimulator, DEFAULTS.agentsUseSimulator),
    sizesSidebarPerChat: asBoolean(saved.sizesSidebarPerChat, DEFAULTS.sizesSidebarPerChat),
    freesChatsAfter: CHAT_SPACE_AFTER.find((one) => one === saved.freesChatsAfter) ?? DEFAULTS.freesChatsAfter,
    archivesChatsAfter:
      CHAT_ARCHIVE_AFTER.find((one) => one === saved.archivesChatsAfter) ?? DEFAULTS.archivesChatsAfter,
    archivesMergedChats: asBoolean(saved.archivesMergedChats, DEFAULTS.archivesMergedChats),
    chatPlace: isPlace(saved.chatPlace) ? saved.chatPlace : DEFAULTS.chatPlace,
    projectPlaces: Object.fromEntries(
      Object.entries(saved.projectPlaces ?? {}).filter((entry): entry is [string, Place] => isPlace(entry[1])),
    ),
    keptAgents: isIdList(saved.keptAgents) ? saved.keptAgents : DEFAULTS.keptAgents,
    chatAgent: typeof saved.chatAgent === "string" ? saved.chatAgent : DEFAULTS.chatAgent,
    chatModels: asModels(saved.chatModels),
    chatModes: asIds(saved.chatModes),
    starredModels: asIdLists(saved.starredModels),
    notifiesOfAnswers: asBoolean(saved.notifiesOfAnswers ?? before, DEFAULTS.notifiesOfAnswers),
    notifiesOfEnds: asBoolean(saved.notifiesOfEnds ?? before, DEFAULTS.notifiesOfEnds),
    notifiesWithSound: asBoolean(saved.notifiesWithSound, DEFAULTS.notifiesWithSound),
    creditsKraken: asBoolean(saved.creditsKraken, DEFAULTS.creditsKraken),
    pushesCommits: asBoolean(saved.pushesCommits, DEFAULTS.pushesCommits),
    webSearch: SEARCH_ENGINES.find((engine) => engine === saved.webSearch) ?? DEFAULTS.webSearch,
    webHome: typeof saved.webHome === "string" ? saved.webHome : DEFAULTS.webHome,
    voice: asVoice(saved.voice),
    theme: typeof saved.theme === "string" ? saved.theme : DEFAULTS.theme,
    animations: asBoolean(saved.animations, DEFAULTS.animations),
    looksForUpdates: asBoolean(saved.looksForUpdates, DEFAULTS.looksForUpdates),
    sendCrashReports: asBoolean(saved.sendCrashReports, DEFAULTS.sendCrashReports),
    sendPerformanceReports: asBoolean(saved.sendPerformanceReports, DEFAULTS.sendPerformanceReports),
    sendUsage: asBoolean(saved.sendUsage, DEFAULTS.sendUsage),
    skippedUpdate: typeof saved.skippedUpdate === "string" ? saved.skippedUpdate : DEFAULTS.skippedUpdate,
    splash: asBoolean(saved.splash, DEFAULTS.splash),
    cat: asBoolean(saved.cat, DEFAULTS.cat),
    catPlace: CAT_PLACES.find((place) => place === saved.catPlace) ?? DEFAULTS.catPlace,
  };
}

function asVoice(value: unknown): VoiceSettings {
  const saved = (value ?? {}) as Partial<Record<keyof VoiceSettings, unknown>>;
  const { voice } = DEFAULTS;
  // Version 0.2.27 also kept how a word sounds.
  const wordOf = (entry: unknown) => (typeof entry === "string" ? entry : (entry as { word?: unknown } | null)?.word);
  return {
    language: typeof saved.language === "string" ? saved.language : voice.language,
    writes: VOICE_WRITES.find((one) => one === saved.writes) ?? voice.writes,
    cleans: VOICE_CLEANS.find((one) => one === saved.cleans) ?? voice.cleans,
    words: Array.isArray(saved.words) ? saved.words.map(wordOf).filter((word) => typeof word === "string") : [],
  };
}

function asModels(value: unknown): Record<string, ChosenModel> {
  const isModel = (model: unknown): model is ChosenModel =>
    typeof (model as ChosenModel | null)?.id === "string" &&
    typeof (model as ChosenModel).name === "string" &&
    ["string", "undefined"].includes(typeof (model as ChosenModel).effort);
  return Object.fromEntries(Object.entries(value ?? {}).filter(([, model]) => isModel(model)));
}

const isPlace = (value: unknown): value is Place => value === "project" || value === "worktree";

function asIds(value: unknown): Record<string, string> {
  return Object.fromEntries(Object.entries(value ?? {}).filter(([, id]) => typeof id === "string"));
}

function isIdList(ids: unknown): ids is string[] {
  return Array.isArray(ids) && ids.every((id) => typeof id === "string");
}

function asIdLists(value: unknown): Record<string, string[]> {
  return Object.fromEntries(Object.entries(value ?? {}).filter(([, ids]) => isIdList(ids)));
}

const asFontSize = (value: unknown) => clampFontSize(typeof value === "number" ? value : Number.NaN);

function asBoolean(value: unknown, fallback: boolean): boolean {
  return typeof value === "boolean" ? value : fallback;
}

export function clampFontSize(size: number): number {
  const { min, max } = FONT_SIZE;
  return Number.isFinite(size) ? Math.round(Math.min(max, Math.max(min, size))) : DEFAULTS.terminalFontSize;
}

/** The next size up or down, or 100% for 0. */
export function stepScale(scale: AppScale, by: number): AppScale {
  if (by === 0) return DEFAULTS.appScale;
  return APP_SCALES[Math.min(APP_SCALES.length - 1, Math.max(0, APP_SCALES.indexOf(scale) + by))];
}

/** What the user chose, kept between launches. */
export const useSettingsStore = defineStore("settings", () => {
  const settings = reactive(load());

  // CSS reads this to turn off every transition and animation at once.
  function applyMotion(): void {
    document.documentElement.dataset.motion = settings.animations ? "on" : "off";
  }
  applyMotion();

  /** Why the app does not have the chosen size. */
  const scaleProblem = shallowRef("");
  async function applyScale(): Promise<void> {
    try {
      await applyZoom(settings.appScale);
      scaleProblem.value = "";
    } catch (reason) {
      scaleProblem.value = `The size could not be changed. Restart KrakenCode and choose it again. (${reason})`;
      console.error(scaleProblem.value);
    }
  }
  watch(() => settings.appScale, applyScale);

  watch(settings, (next) => {
    localStorage.setItem(STORAGE_KEY, JSON.stringify(next));
    applyMotion();
  });

  /** The models, the modes, the stars and the places of single projects are chosen elsewhere, so they stay. */
  function reset(): void {
    const { chatModels: _, chatModes: __, starredModels: ___, projectPlaces: ____, ...defaults } = DEFAULTS;
    // The user wrote the dictionary, so it stays too.
    Object.assign(settings, { ...defaults, voice: { ...defaults.voice, words: settings.voice.words } });
  }

  return { ...toRefs(settings), reset, applyScale, scaleProblem };
});
