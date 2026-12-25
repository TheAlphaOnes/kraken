import { invoke } from "@tauri-apps/api/core";

/** Mirrors `src-tauri/src/servers/mod.rs`. */

/** The id of the server that the app has by itself. The user can only turn it on and off. */
export const BROWSER = "browser";

export type Runs = { type: "command"; program: string; args: string[] } | { type: "address"; url: string };

export interface Tool {
  name: string;
  description: string;
  /** About how much of the context it takes. */
  tokens: number;
}

export interface Server {
  id: string;
  /** What the agents call it. */
  name: string;
  runs: Runs;
  /** The names of its variables, or of its headers. The values stay in the keychain. */
  values: string[];
  isOn: boolean;
  /** Null for all projects. */
  project: string | null;
  isSignedIn: boolean;
  /** What it runs or its host, without what looks like a key. */
  line: string;
  problem: string | null;
  needsSignIn: boolean;
  /** Null until it was asked. */
  tools: Tool[] | null;
  /** For a terminal, when a program is missing that the app knows. */
  installCommand: string | null;
}

export interface ServerDraft {
  name: string;
  runs: Runs;
  /** Null keeps the value from before. */
  values: [name: string, value: string | null][];
  isForProject: boolean;
}

/** An agent that does not get all servers. */
export interface Clash {
  agent: string;
  /** It has servers with these names in its own settings. */
  names: string[];
  /** It takes none, because a company decides its servers. */
  isManaged: boolean;
}

/** A server that an agent gets in a new session. */
export interface ReachableServer {
  name: string;
  /** It is in the settings of the agent, and not in the list of the app. */
  isOwn: boolean;
  needsSignIn: boolean;
}

/** A server in the settings of an agent. */
export interface FoundServer {
  key: string;
  name: string;
  sources: string[];
  line: string;
  problem: string | null;
  /** One like this is in the list. */
  isKnown: boolean;
}

/** For the browsers of new chats. */
export interface BrowserSettings {
  showsWindow: boolean;
  keepsLogins: boolean;
}

export const browserApi = {
  settings: () => invoke<BrowserSettings>("browser_settings"),
  /** Without `keepsLogins`, those that were kept are removed. */
  change: (settings: BrowserSettings) => invoke<void>("browser_change", { settings }),
};

export const serversApi = {
  list: (project: string) => invoke<Server[]>("server_list", { project }),
  /** Asks the user in a dialog of the system when it would run something new. False after a cancel. */
  save: (project: string, id: string | null, draft: ServerDraft) =>
    invoke<boolean>("server_save", { project, id, draft }),
  switch: (id: string, isOn: boolean) => invoke<void>("server_switch", { id, isOn }),
  remove: (id: string) => invoke<void>("server_remove", { id }),
  /** Starts it to ask for its tools. The list then has them, or what went wrong. */
  check: (project: string, id: string) => invoke<void>("server_check", { project, id }),
  clashes: (project: string, agents: string[]) => invoke<Clash[]>("server_clashes", { project, agents }),
  reachable: (project: string, agent: string) => invoke<ReachableServer[]>("server_reachable", { project, agent }),
  found: (project: string) => invoke<{ servers: FoundServer[]; problems: string[] }>("server_found", { project }),
  /** Copies those with these keys. Returns how many. */
  import: (project: string, keys: string[]) => invoke<number>("server_import", { project, keys }),
  /** Ends when the user has signed in, in the browser. */
  signIn: (id: string) => invoke<void>("server_sign_in", { id }),
  cancelSignIn: () => invoke<void>("server_cancel_sign_in"),
  signOut: (id: string) => invoke<void>("server_sign_out", { id }),
};
