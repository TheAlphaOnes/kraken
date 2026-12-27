import type { InjectionKey } from "vue";

/** Opens an address that is not one of the web, such as `src/main.ts:12`. */
export const OPEN_LOCAL: InjectionKey<(address: string) => void> = Symbol("open local");

/** Loads a picture of the folder that a chat works in, so that Markdown in the thread can show it. */
export const PICTURE_LOCAL: InjectionKey<(address: string) => Promise<string>> = Symbol("picture local");

/** A file as agents name it in their text: with a folder, a line, or both. */
const FILE = /^(?=.*[/:])[\w@.+~/-]*[\w-]\.[a-z]\w{0,9}(?::\d+(?:[-:]\d+)?)?$/i;

export const isFileName = (text: string): boolean => FILE.test(text) && !text.includes("//");

/** The file and its line, from 1. Links also write the line as `#L12`. */
export function splitAddress(address: string): { path: string; line: number | null } {
  const [, path = address, line, hashLine] = /^(.*?)(?::(\d+)(?:[-:]\d+)?|#L(\d+).*)?$/.exec(address) ?? [];
  return { path: decode(path), line: Number(line ?? hashLine) || null };
}

function decode(path: string): string {
  try {
    return decodeURIComponent(path);
  } catch {
    return path; // A name with a percent sign of its own.
  }
}
