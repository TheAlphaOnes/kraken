import { defineStore } from "pinia";
import { shallowReactive, watch } from "vue";
import { useSettingsStore, type ChosenModel } from "../../../lib/settings";
import { krakenSkills } from "../../project/kraken-api";
import { useProjectStore } from "../../project/project-store";
import { AGENTS } from ".";
import type { Agent, AgentState, Command, Mode, Model, Offer, Skill } from "./agent";

/** What is known about the models and the modes of an agent. */
export type Listing =
  | { type: "loading" }
  | { type: "ready"; models: Model[]; modes: Mode[] }
  | Exclude<AgentState, { type: "ready" }>
  | { type: "failed"; message: string };

/** Who answers in one chat, and how. Each chat keeps its own. */
export interface Setup {
  /** The id of an agent. One that does not exist is the first agent. */
  agent: string;
  /** Null is the agent's default. */
  model: ChosenModel | null;
  /** The id of a mode. Null is the agent's default. */
  mode: string | null;
}

/** What each agent offers, and the choices that a new chat starts with. */
export const useAgentsStore = defineStore("agents", () => {
  const settings = useSettingsStore();
  const projects = useProjectStore();

  function agentOf({ agent }: Pick<Setup, "agent">): Agent {
    return AGENTS.find(({ id }) => id === agent) ?? AGENTS[0];
  }

  /** The last choices of the user. */
  function newSetup(agent = settings.chatAgent): Setup {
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

  /** The mode that the agent works in. Missing until the modes are listed. */
  function modeFor(setup: Setup): Mode | undefined {
    const listing = listingOf(agentOf(setup));
    if (listing.type !== "ready") return undefined;
    const { modes } = listing;
    return modes.find(({ id }) => id === setup.mode) ?? modes.find(({ isDefault }) => isDefault);
  }

  /** Asks all agents at once. One that was not ready is asked again. */
  function loadListings(): void {
    for (const agent of AGENTS) {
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
      const state = await agent.state(project);
      if (state.type !== "ready") {
        listings[agent.id] = state;
        return;
      }
      const [models, modes] = await Promise.all([agent.models(project), agent.modes(project)]);
      listings[agent.id] = { type: "ready", models, modes };
    } catch (reason) {
      listings[agent.id] = {
        type: "failed",
        message: reason instanceof Error ? reason.message : String(reason),
      };
    }
  }

  // What was asked for too early can now be answered.
  watch(
    () => projects.openPath,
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

  function openProject(): string {
    if (!projects.openPath) throw new Error("Open a folder to use skills and commands.");
    return projects.openPath;
  }

  /** Those in `.kraken/skills`, and those of the agent. */
  async function findSkills(agent: Agent): Promise<Skill[]> {
    const project = openProject();
    const own = await krakenSkills(project);
    const offered = await offerOf(agent, project).catch((reason) => {
      if (own.length === 0) throw reason;
      console.error("Could not list the skills of the agent.", reason);
      return { skills: [] };
    });
    return [...own, ...offered.skills.filter(({ id }) => !own.some((skill) => skill.id === id))];
  }

  async function findCommands(agent: Agent): Promise<Command[]> {
    return (await offerOf(agent, openProject())).commands;
  }

  return {
    listings,
    agentOf,
    newSetup,
    chooseDefault,
    withAgent,
    withModel,
    withEffort,
    withMode,
    modelFor,
    modeFor,
    isStarred,
    toggleStar,
    listingOf,
    loadListings,
    findSkills,
    findCommands,
  };
});
