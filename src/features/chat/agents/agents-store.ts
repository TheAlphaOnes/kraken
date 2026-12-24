import { defineStore } from "pinia";
import { computed, shallowReactive, shallowRef, watch } from "vue";
import { useSettingsStore, type ChosenModel } from "../../../lib/settings";
import { krakenSkills } from "../../project/kraken-api";
import { useProjectStore } from "../../project/project-store";
import { BUILT_IN } from ".";
import { effortLabel } from "./effort";
import type { Agent, AgentListing, Command, Mode, Model, Offer, Skill } from "./agent";
import { agentApi, type Account, type AddedAgent, type CustomAgent } from "./api";
import { localAgent } from "./local-agent";

/** What is known about the models and the modes of an agent. */
export type Listing = AgentListing | { type: "loading" } | { type: "failed"; message: string };

/** Who answers in one chat, and how. Each chat keeps its own. */
export interface Setup {
  /** The id of an agent. One that does not exist is the first agent. */
  agent: string;
  /** Null is the agent's default. */
  model: ChosenModel | null;
  /** The id of a mode. Null is the agent's default. */
  mode: string | null;
}

/** For a model that is not in the list, such as "claude-haiku-5-5-20260101" or "maker/model". */
function plainModelName(id: string): string {
  const name = id.slice(id.lastIndexOf("/") + 1);
  const [, family, version] = /^claude-([a-z]+)-(\d{1,2}(?:-\d{1,2})?)(?:-\d{8})?$/.exec(name) ?? [];
  return family ? `${family.charAt(0).toUpperCase()}${family.slice(1)} ${version.replace("-", ".")}` : name;
}

/** What each agent offers, and the choices that a new chat starts with. */
export const useAgentsStore = defineStore("agents", () => {
  const settings = useSettingsStore();
  const projects = useProjectStore();

  const added = shallowRef<AddedAgent[]>([]);
  const accounts = shallowRef<Account[]>([]);
  /** Those of the app, each with the other accounts for it, then those that the user added. */
  const all = computed((): Agent[] => [
    ...BUILT_IN.flatMap((agent) => [
      agent,
      ...accounts.value
        .filter(({ id }) => id.startsWith(`${agent.id}@`))
        .map(({ id, name }) => ({ ...localAgent(id, `${agent.name} (${name})`), accountOf: agent.id })),
    ]),
    ...added.value.map(({ id, name, command, icon }) => localAgent(id, name, command, icon ?? undefined)),
  ]);
  /** Those that the user wants to see. */
  const kept = computed(() =>
    all.value.filter(({ id, command, accountOf }) => command || accountOf || settings.keptAgents.includes(id)),
  );
  /** The one for new chats. */
  const preferred = computed(
    () => kept.value.find(({ id }) => id === settings.chatAgent) ?? kept.value[0] ?? BUILT_IN[0],
  );
  /** The settings show the page to add an agent. */
  const isAdding = shallowRef(false);
  /** Why the added agents or accounts are not there. */
  const addedError = shallowRef("");

  async function loadAdded(): Promise<void> {
    try {
      [added.value, accounts.value] = await Promise.all([agentApi.added(), agentApi.accounts()]);
      addedError.value = "";
    } catch (reason) {
      addedError.value = String(reason);
    }
  }
  void loadAdded();

  function agentOf({ agent }: Pick<Setup, "agent">): Agent {
    return all.value.find(({ id }) => id === agent) ?? preferred.value;
  }

  /** The setup that a chat works with, also after its agent was removed. */
  function usable(setup: Setup): Setup {
    const { id } = agentOf(setup);
    return id === setup.agent ? setup : newSetup(id);
  }

  /** False when the user changed their mind. */
  async function add(agent: CustomAgent): Promise<boolean> {
    const isAdded = await agentApi.add(agent);
    if (isAdded) await loadAdded();
    return isAdded;
  }

  /** The user signs in to it afterwards. */
  async function addAccount(agent: string, name: string): Promise<void> {
    await agentApi.addAccount(agent, name);
    await loadAdded();
  }

  /** Shows one of the app again. */
  function keep({ id }: Agent): void {
    if (!settings.keptAgents.includes(id)) settings.keptAgents = [...settings.keptAgents, id];
  }

  /** Adds or updates one of the public list. */
  async function addListed(id: string): Promise<boolean> {
    const isAdded = await agentApi.addListed(id);
    if (isAdded) {
      forget(id);
      await loadAdded();
    }
    return isAdded;
  }

  /** One of the app is only hidden, and its chats go on with it. */
  async function remove({ id, command, accountOf }: Agent): Promise<void> {
    if (accountOf) {
      await agentApi.removeAccount(id);
      forget(id);
      await loadAdded();
      return;
    }
    if (!command) {
      settings.keptAgents = settings.keptAgents.filter((kept) => kept !== id);
      return;
    }
    await agentApi.remove(id);
    forget(id);
    await loadAdded();
  }

  /** The last choices of the user. */
  function newSetup(agent = preferred.value.id): Setup {
    return {
      agent,
      model: settings.chatModels[agent] ?? null,
      mode: settings.chatModes[agent] ?? null,
    };
  }

  /** The agent for new chats, as the settings show it. */
  function chooseDefault(agent: Agent): void {
    settings.chatAgent = agent.id;
  }

  /** Another agent starts with what was last chosen for it. */
  function withAgent(agent: Agent): Setup {
    settings.chatAgent = agent.id;
    return newSetup(agent.id);
  }

  /** Keeps the effort when the new model has it too. */
  function withModel(setup: Setup, agent: Agent, model: Model): Setup {
    const effort = setup.agent === agent.id ? setup.model?.effort : undefined;
    const isKnown = effort !== undefined && model.efforts.includes(effort);
    // Codex keeps the last effort until it gets another, so its default is sent too.
    const next = setup.agent === agent.id ? setup : withAgent(agent);
    return withEffort(next, model, isKnown ? effort : (model.defaultEffort ?? null));
  }

  function withEffort(setup: Setup, { id, name, detail }: Model, effort: string | null): Setup {
    const model: ChosenModel = {
      id,
      name,
      detail,
      effort: effort ?? undefined,
    };
    settings.chatModels = { ...settings.chatModels, [setup.agent]: model };
    return { ...setup, model };
  }

  function withMode(setup: Setup, { id }: Mode): Setup {
    settings.chatModes = { ...settings.chatModes, [setup.agent]: id };
    return { ...setup, mode: id };
  }

  function isStarred(agent: Agent, model: Model): boolean {
    return settings.starredModels[agent.id]?.includes(model.id) ?? false;
  }

  function toggleStar(agent: Agent, model: Model): void {
    const starred = settings.starredModels[agent.id] ?? [];
    settings.starredModels = {
      ...settings.starredModels,
      [agent.id]: isStarred(agent, model) ? starred.filter((id) => id !== model.id) : [...starred, model.id],
    };
  }

  /** By the id of the agent. Kept until the app closes, so the models show at once the next time. */
  const listings = shallowReactive<Record<string, Listing>>({});

  function listingOf(agent: Agent): Listing {
    return listings[agent.id] ?? { type: "loading" };
  }

  /** The model that will answer. Missing until the models are listed. */
  function modelFor(setup: Setup): Model | undefined {
    const listing = listingOf(agentOf(setup));
    if (listing.type !== "ready") return undefined;
    return listing.models.find(({ id, isDefault }) => (setup.model ? id === setup.model.id : isDefault));
  }

  /** Such as "Haiku 5.5, High", for a subagent. Empty when its agent did not tell. */
  function setupText(agent: string, model?: string, effort?: string): string {
    const listing = listings[agent];
    const listed = listing?.type === "ready" ? listing.models.find(({ id }) => id === model) : undefined;
    const name = listed?.name ?? (model && plainModelName(model));
    return [name, effort && effortLabel(effort)].filter(Boolean).join(", ");
  }

  /** The mode that the agent works in. Missing until the modes are listed. */
  function modeFor(setup: Setup): Mode | undefined {
    const listing = listingOf(agentOf(setup));
    if (listing.type !== "ready") return undefined;
    const { modes } = listing;
    return modes.find(({ id }) => id === setup.mode) ?? modes.find(({ isDefault }) => isDefault);
  }

  /** Asks these agents at once. One that was not ready is asked again. */
  function loadListings(asked: readonly Agent[] = kept.value): void {
    for (const agent of asked) {
      const known = listings[agent.id]?.type;
      if (known !== "ready" && known !== "loading") void loadListing(agent);
    }
  }

  async function loadListing(agent: Agent): Promise<void> {
    const project = projects.openPath;
    if (!project) {
      listings[agent.id] = {
        type: "failed",
        message: "Open a folder first. The agent works in it.",
      };
      return;
    }
    listings[agent.id] = { type: "loading" };
    try {
      listings[agent.id] = await agent.listing(project);
    } catch (reason) {
      listings[agent.id] = {
        type: "failed",
        message: reason instanceof Error ? reason.message : String(reason),
      };
    }
  }

  async function signIn(agent: Agent, method: string): Promise<void> {
    if (!projects.openPath) throw new Error("Open a folder first. The agent works in it.");
    await agent.signIn(projects.openPath, method);
    await loadListing(agent);
  }

  // What was asked for too early can now be answered, and an added agent is new.
  watch(
    () => [projects.openPath, added.value, accounts.value],
    () => {
      if (Object.keys(listings).length > 0) loadListings();
    },
  );

  /** Asked once for each agent and project, because starting an agent takes a moment. */
  const offers = new Map<string, Promise<Offer>>();

  function offerOf(agent: Agent, project: string): Promise<Offer> {
    const key = `${agent.id} ${project}`;
    let offer = offers.get(key);
    if (!offer) {
      offer = agent.offer(project);
      offers.set(key, offer);
      offer.catch(() => offers.delete(key)); // The next time asks again.
    }
    return offer;
  }

  // What the project itself offers is told only once the user trusts it.
  watch(
    () => projects.doubts,
    (doubts, before) => before && !doubts && offers.clear(),
  );

  /** What was known about an agent that now runs something else. */
  function forget(id: string): void {
    delete listings[id];
    for (const key of offers.keys()) if (key.startsWith(`${id} `)) offers.delete(key);
  }

  /** After the skills of a project changed. */
  const forgetOffers = () => offers.clear();

  function openProject(): string {
    if (!projects.openPath) throw new Error("Open a folder to use skills and commands.");
    return projects.openPath;
  }

  /** Those in `.kraken/skills`, those of the agent, and those in the project that it does not tell. Each one once. */
  async function findSkills(agent: Agent): Promise<Skill[]> {
    const project = openProject();
    const inProject = await krakenSkills(project);
    const offered = await offerOf(agent, project).catch((reason) => {
      if (inProject.length === 0) throw reason;
      console.error("Could not list the skills of the agent.", reason);
      return { skills: [] };
    });
    const isOwn = ({ path }: Skill) => !!path?.startsWith(".kraken/");
    const all = [...inProject.filter(isOwn), ...offered.skills, ...inProject.filter((skill) => !isOwn(skill))];
    // Some agents name a skill by its title and not by its folder.
    const keys = all.map(({ id }) => id.toLowerCase().replace(/[^\p{L}\p{N}._]+/gu, "-"));
    return all.filter((_, i) => keys.indexOf(keys[i]) === i);
  }

  async function findCommands(agent: Agent): Promise<Command[]> {
    return (await offerOf(agent, openProject())).commands;
  }

  return {
    all,
    kept,
    preferred,
    isAdding,
    addedError,
    keep,
    add,
    addAccount,
    addListed,
    remove,
    signIn,
    agentOf,
    usable,
    newSetup,
    chooseDefault,
    withAgent,
    withModel,
    withEffort,
    withMode,
    modelFor,
    setupText,
    modeFor,
    isStarred,
    toggleStar,
    listingOf,
    loadListings,
    forgetOffers,
    findSkills,
    findCommands,
  };
});
