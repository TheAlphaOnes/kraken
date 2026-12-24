import { nameOf, readCommandLine } from "../../chat/agents/command-line";
import type { Runs } from "./api";

/** What a text says about a server. */
export interface ReadServer {
  name: string;
  runs: Runs;
  values: [name: string, value: string][];
}

const LONGEST_NAME = 40;
const OLD_KIND =
  "This server is one of the old kind (SSE), which KrakenCode does not support. Look for a newer address.";
/** What instructions write in the place of a value. */
const PLACEHOLDER = /^(<.*>|\[.*\]|\.\.\.|…|x{3,}|\*+|(insert|enter|add|replace|put)?[-_ ]*your[-_ ].*)$/i;

/**
 * Reads what the instructions of a server show: a command, an address, the settings of an
 * agent as JSON, or a line such as `claude mcp add`. Throws when it is none of these.
 */
export function readServers(text: string): ReadServer[] {
  const written = text.trim();
  const isSettings = /^["{]/.test(written) && written.includes(":");
  const found = isSettings ? readSettings(written) : [readLine(written)];
  return found.map((server) => ({
    ...server,
    name: soundName(server.name || guessName(server.runs)),
    values: server.values.map(([name, value]): [string, string] => [name, PLACEHOLDER.test(value) ? "" : value]),
  }));
}

/** The text that gives the same server again, without its values. */
export function writeRuns(runs: Runs): string {
  if (runs.type === "address") return runs.url;
  const quoted = (word: string) => (/^[\w@%+=:,./~-]+$/.test(word) ? word : `'${word.replace(/'/g, `'\\''`)}'`);
  return [runs.program, ...runs.args].map(quoted).join(" ");
}

/** True when an argument looks like a key, which other programs can see. */
export function showsKey(runs: Runs): boolean {
  const names = /(key|token|secret|password)/i;
  if (runs.type === "address") return /[?&][^=]*(key|token|secret)[^=]*=/i.test(runs.url);
  return runs.args.some((arg, i) => {
    const [name, value] = arg.split("=", 2);
    const next = value ?? runs.args[i + 1];
    return (
      /^(sk-|ghp_|github_pat_)/.test(arg) || (arg.startsWith("-") && names.test(name) && !!next && !/^-/.test(next))
    );
  });
}

const isObject = (value: unknown): value is Record<string, unknown> =>
  typeof value === "object" && value !== null && !Array.isArray(value);
const textIn = (value: unknown) => (typeof value === "string" ? value : "");
const pairsIn = (value: unknown) =>
  isObject(value) ? Object.entries(value).map(([name, value]): [string, string] => [name, String(value)]) : [];

function parse(text: string): unknown {
  // Many instructions show only the inner part, or leave a comma at the end.
  for (const variant of [text, `{${text.replace(/,\s*$/, "")}}`]) {
    try {
      return JSON.parse(variant);
    } catch {
      // The next one can be right.
    }
  }
  throw new Error("This JSON is not complete. Copy all of it, with its brackets.");
}

function readSettings(text: string): ReadServer[] {
  const settings = parse(text);
  if (!isObject(settings)) throw new Error("This JSON has no server.");
  const isServer = (value: unknown) =>
    isObject(value) && ["command", "url", "serverUrl", "httpUrl"].some((key) => key in value);
  if (isServer(settings)) return [readOne("", settings)];
  const lists = [
    settings.mcpServers,
    settings.servers,
    settings.mcp,
    isObject(settings.mcp) && settings.mcp.servers,
    settings,
  ];
  for (const list of lists) {
    const found = isObject(list) ? Object.entries(list).filter(([, value]) => isServer(value)) : [];
    if (found.length > 0) return found.map(([name, value]) => readOne(name, value as Record<string, unknown>));
  }
  throw new Error("This JSON has no server. It needs a “command” or a “url”.");
}

function readOne(name: string, server: Record<string, unknown>): ReadServer {
  if (server.type === "sse") throw new Error(OLD_KIND);
  const url = textIn(server.url) || textIn(server.serverUrl) || textIn(server.httpUrl);
  if (url) return { name, runs: { type: "address", url }, values: pairsIn(server.headers) };
  // OpenCode has the program and its arguments in one list.
  const words = (value: unknown) => (Array.isArray(value) ? value.map(String) : []);
  const [program = "", ...args] = Array.isArray(server.command)
    ? words(server.command)
    : [textIn(server.command), ...words(server.args)];
  return { name, runs: { type: "command", program, args }, values: pairsIn(server.env ?? server.environment) };
}

function readLine(text: string): ReadServer {
  if (/^https?:\/\/\S+$/i.test(text)) return { name: "", runs: { type: "address", url: text }, values: [] };
  const { program, args, environment } = readCommandLine(text);
  if (args[0] === "mcp" && args[1] === "add") return readAdd(args.slice(2));
  return { name: "", runs: { type: "command", program, args }, values: environment };
}

/** The rest of `claude mcp add` or `codex mcp add`. */
function readAdd(words: string[]): ReadServer {
  const values: [string, string][] = [];
  const plain: string[] = [];
  let url = "";
  const pair = (text = "", mark: string) => {
    const at = text.indexOf(mark);
    if (at > 0) values.push([text.slice(0, at).trim(), text.slice(at + 1).trim()]);
  };
  for (let i = 0; i < words.length; i++) {
    const word = words[i];
    if (word === "--") {
      plain.push(...words.slice(i + 1));
      break;
    }
    // What follows the command belongs to it.
    if (plain.length > 1 && !/^https?:/.test(plain[1])) plain.push(word);
    else if (word === "-e" || word === "--env") pair(words[++i], "=");
    else if (word === "-H" || word === "--header") pair(words[++i], ":");
    else if (word === "--url") url = words[++i] ?? "";
    else if (word === "-t" || word === "--transport") {
      if (words[++i] === "sse") throw new Error(OLD_KIND);
    } else if (word === "-s" || word === "--scope") i++;
    else plain.push(word);
  }
  const [name = "", first = "", ...args] = plain;
  if (/^https?:/.test(first)) url = first;
  return { name, runs: url ? { type: "address", url } : { type: "command", program: first, args }, values };
}

function guessName(runs: Runs): string {
  if (runs.type === "command") return nameOf({ ...runs, environment: [] });
  try {
    const parts = new URL(runs.url).hostname.split(".").filter((part) => !/^(mcp|www|api)$/.test(part));
    return parts.length > 1 ? parts[parts.length - 2] : (parts[0] ?? "");
  } catch {
    return "";
  }
}

/** Agents allow only letters, digits and hyphens. */
function soundName(name: string): string {
  const words = name.split(/[^A-Za-z0-9_]+|_{2,}/).filter(Boolean);
  // Most names say that it is a server, which every one of them is.
  const own = words.filter((word) => !/^(mcp|server)$/i.test(word));
  return (own.length > 0 ? own : words).join("-").toLowerCase().slice(0, LONGEST_NAME);
}
