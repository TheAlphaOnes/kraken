import { toRaw } from "vue";
import type { krakenOf } from "../project/kraken-api";
import { toText } from "./chat-file";

/**
 * Saves a chat by sending only what changed since the last save. Messages are changed in many places, so
 * nothing marks them: a fingerprint of each line tells which ones are as they were.
 */

/** What the last save wrote. */
export interface LastSave {
  version: string;
  /** One for each line after the header. */
  marks: string[];
  /** Of the whole file, which Rust writes each time. */
  size: number;
}

/** Longer strings are sampled, so that a long chat takes only milliseconds. */
const WHOLE = 128;
const ENDS = 32;
const WINDOWS = 8;
const WINDOW = 8;

/** A number for each key, which is quicker to mix than its letters. Marks do not outlive the page. */
const keys = new Map<string, number>();

/** Two hashes of one walk. Outside of it, so that no function is made for each line. */
let first = 0;
let second = 0;

function mix(code: number): void {
  first = Math.imul(first ^ code, 0x01000193);
  second = Math.imul(second ^ code, 0x5bd1e995) ^ (second >>> 15);
}

/** Two characters at once, which is twice as quick. */
function mixSpan(text: string, start: number, end: number): void {
  let index = start;
  for (; index + 1 < end; index += 2) mix(text.charCodeAt(index) | (text.charCodeAt(index + 1) << 16));
  if (index < end) mix(text.charCodeAt(index));
}

function mixString(text: string): void {
  mix(text.length);
  if (text.length <= WHOLE) return mixSpan(text, 0, text.length);
  mixSpan(text, 0, ENDS);
  mixSpan(text, text.length - ENDS, text.length);
  const step = Math.floor((text.length - 2 * ENDS) / (WINDOWS + 1));
  for (let window = 1; window <= WINDOWS; window++) {
    mixSpan(text, ENDS + window * step, ENDS + window * step + WINDOW);
  }
}

function mixKey(key: string): void {
  let number = keys.get(key);
  if (number === undefined) keys.set(key, (number = keys.size));
  mix(number);
}

/** Walks the raw object, so that nothing depends on it. */
function mixValue(value: unknown): void {
  if (typeof value === "string") {
    mix(1);
    mixString(value);
  } else if (typeof value === "number") {
    mix(2);
    mixString(String(value));
  } else if (typeof value === "boolean") {
    mix(value ? 3 : 4);
  } else if (typeof value !== "object" || value === null) {
    mix(5);
  } else {
    const raw = toRaw(value) as Record<string, unknown>;
    if (Array.isArray(raw)) {
      mix(6);
      mix(raw.length);
      for (const item of raw) mixValue(item);
      return;
    }
    mix(7);
    for (const key in raw) {
      const item = raw[key];
      // What JSON leaves out.
      if (item === undefined || typeof item === "function") continue;
      mixKey(key);
      mixValue(item);
    }
    mix(8);
  }
}

export function fingerprint(line: unknown): string {
  first = 0x811c9dc5;
  second = 0x01000193;
  mixValue(line);
  return `${first}.${second}`;
}

/**
 * `lines` are the header and the messages. The marks and the text are made before anything is awaited, so that
 * they are of the same moment, while an agent writes.
 */
export async function saveLines(
  files: Pick<ReturnType<typeof krakenOf>, "write" | "append">,
  chat: string,
  lines: readonly object[],
  last?: LastSave,
): Promise<LastSave> {
  const [header, ...messages] = lines;
  const marks = messages.map(fingerprint);
  if (last) {
    let kept = 0;
    while (kept < marks.length && marks[kept] === last.marks[kept]) kept++;
    const added = toText(messages.slice(kept));
    const written = await files.append(chat, JSON.stringify(header), kept, added, last.version);
    if (written.type === "saved") return { version: written.version, size: written.size, marks };
    // Somebody else changed the file, so it gets the whole chat again, as it is now.
    return saveLines(files, chat, lines);
  }
  const written = await files.write(chat, toText(lines));
  if (written.type !== "saved") throw new Error("The chat was not saved. Try again.");
  return { version: written.version, size: written.size, marks };
}
