import type { ThemedToken } from "shiki";
import type { ColorReply, ColorRequest } from "./highlight-worker";

let worker: Worker | null = null;
let lastId = 0;
const waiting = new Map<number, { resolve: (reply: ColorReply) => void; reject: (reason: Error) => void }>();

/** Made with the first code. */
function startWorker(): Worker {
  const started = new Worker(new URL("./highlight-worker.ts", import.meta.url), { type: "module" });
  started.onmessage = ({ data }: MessageEvent<ColorReply>) => {
    waiting.get(data.id)?.resolve(data);
    waiting.delete(data.id);
  };
  // It could not start. The next code tries again.
  started.onerror = (event) => {
    worker = null;
    const reason = new Error(`Could not color the code: ${event.message || "the worker did not start"}`);
    for (const { reject } of waiting.values()) reject(reason);
    waiting.clear();
  };
  return started;
}

async function ask(request: Omit<ColorRequest, "id">) {
  const id = ++lastId;
  worker ??= startWorker();
  const answer = new Promise<ColorReply>((resolve, reject) => waiting.set(id, { resolve, reject }));
  worker.postMessage({ id, ...request } satisfies ColorRequest);
  const reply = await answer;
  if (reply.type === "failed") throw new Error(reply.reason);
  return reply.type === "unknown" ? null : reply;
}

/** The code that was colored last, the oldest first. */
const kept = new Map<string, ThemedToken[][]>();
const KEPT_BLOCKS = 200;
/** Longer code would need too much memory. */
const KEPT_LENGTH = 20_000;
const keyOf = (code: string, language: string) => `${language}\n${code}`;

/** The colored lines, when this code was colored before. */
export const highlighted = (code: string, language: string) => kept.get(keyOf(code, language));

/** Colored lines of code, or null for a language that is not known. `keep` is for code that will not change. */
export async function highlight(code: string, language: string, keep = false): Promise<ThemedToken[][] | null> {
  const lines = (await ask({ code, language }))?.lines;
  if (!lines) return null;
  if (keep && code.length <= KEPT_LENGTH) {
    kept.set(keyOf(code, language), lines);
    if (kept.size > KEPT_BLOCKS) kept.delete(kept.keys().next().value!);
  }
  return lines;
}

/** For code that grows at its end. Lines that are whole stay the same objects, so they are not drawn again. */
export function createGrowingHighlight(): (code: string, language: string) => Promise<ThemedToken[][] | null> {
  const growing = ++lastId;
  let lines: ThemedToken[][] = [];
  return async (code, language) => {
    const reply = await ask({ code, language, growing });
    if (!reply) return null;
    return (lines = [...lines.slice(0, reply.from), ...reply.lines]);
  };
}
