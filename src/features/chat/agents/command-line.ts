export interface CommandLine {
  program: string;
  args: string[];
  /** Those written in front of the program, as `NAME=value`. */
  environment: [name: string, value: string][];
}

const ASSIGNMENT = /^([A-Za-z_][A-Za-z0-9_]*)=(.*)$/s;

/** Reads a command as a terminal would, with quotes and backslashes. Nothing is run or replaced. */
export function readCommandLine(text: string): CommandLine {
  const words: string[] = [];
  let word: string | null = null;
  let quote = "";
  for (let i = 0; i < text.length; i++) {
    const letter = text[i];
    const next = text[i + 1];
    // Between double quotes, a backslash only counts before these.
    const escapes = letter === "\\" && next !== undefined && (quote === "" || (quote === '"' && /["\\$`]/.test(next)));
    if (escapes) {
      // A line that goes on, as in many instructions.
      if (next !== "\n") word = (word ?? "") + next;
      i++;
    } else if (quote) {
      if (letter === quote) quote = "";
      else word += letter;
    } else if (letter === '"' || letter === "'") {
      quote = letter;
      word ??= "";
    } else if (/\s/.test(letter)) {
      if (word !== null) words.push(word);
      word = null;
    } else word = (word ?? "") + letter;
  }
  if (quote) throw new Error(`The command has a ${quote} that is not closed.`);
  if (word !== null) words.push(word);

  const start = words.findIndex((known) => !ASSIGNMENT.test(known));
  const assignments = start < 0 ? words : words.slice(0, start);
  const [program = "", ...args] = start < 0 ? [] : words.slice(start);
  return {
    program,
    args,
    environment: assignments.map((known): [string, string] => {
      const [, name, value] = ASSIGNMENT.exec(known) ?? [];
      return [name, value];
    }),
  };
}

/** Programs that only start another one, which is the agent. */
const LAUNCHERS = new Set(["npx", "bunx", "uvx", "pnpx", "node", "bun", "deno", "python", "python3"]);

/** A first name for the agent, from what it runs. */
export function nameOf({ program, args }: CommandLine): string {
  const base = (path: string) => path.split(/[\\/]/).pop() ?? "";
  const started = LAUNCHERS.has(base(program)) ? args.find((arg) => !arg.startsWith("-")) : program;
  const words = base(started ?? "")
    .replace(/(.)@.*$/, "$1") // The version of a package.
    .replace(/\.(exe|cmd|[cm]?js|ts|py)$/, "")
    .split(/[-_]+/)
    .filter(Boolean);
  return words.map((word) => word[0].toUpperCase() + word.slice(1)).join(" ");
}
