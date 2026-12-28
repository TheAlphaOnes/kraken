import { Extension, type Editor } from "@tiptap/core";
import { Plugin, PluginKey, type Transaction } from "@tiptap/pm/state";
import { Decoration, DecorationSet } from "@tiptap/pm/view";
import type { Turn, Writer } from "./voice-store";

interface State {
  /** Where the words stand. Null while there are none, and then the next ones come to the cursor. */
  at: number | null;
  /** What this dictation wrote. */
  said: DecorationSet;
}

type Step = { at: number | null } | { said: [from: number, to: number] } | "forget";

const KEY = new PluginKey<State>("live-words");
/** Between words that arrive together, so that they still come one by one. */
const STAGGER = 45;

/**
 * Shows what the user says in the message box while they speak. These words are
 * not in the message yet: they change until the sentence is over, and then its
 * clean text takes their place.
 */
export function createLiveWords(missing: (text: string) => void) {
  const root = document.createElement("span");
  root.className = "live-words";
  root.contentEditable = "false";
  let editor: Editor | null = null;

  const plugin = new Plugin<State>({
    key: KEY,
    state: {
      init: () => ({ at: null, said: DecorationSet.empty }),
      apply(tr, { at, said }) {
        const step = tr.getMeta(KEY) as Step | undefined;
        const next = { at: at === null ? null : tr.mapping.map(at), said: said.map(tr.mapping, tr.doc) };
        if (step === "forget") next.said = DecorationSet.empty;
        else if (step && "at" in step) next.at = step.at;
        else if (step) next.said = next.said.add(tr.doc, [Decoration.inline(...step.said, { class: "said" })]);
        return next;
      },
    },
    props: {
      decorations(state) {
        const { at, said } = KEY.getState(state)!;
        if (at === null) return said;
        // Before the cursor, as text that was typed.
        return said.add(state.doc, [Decoration.widget(at, root, { key: "live", side: -1, ignoreSelection: true })]);
      },
    },
  });

  const extension = Extension.create({
    name: "liveWords",
    onCreate: ({ editor: created }) => void (editor = created),
    addProseMirrorPlugins: () => [plugin],
  });

  const own = () => (editor && !editor.isDestroyed ? editor : null);
  const go = (step: Step, tr: Transaction) => own()?.view.dispatch(tr.setMeta(KEY, step));
  const placeIn = ({ state }: Editor) => KEY.getState(state)?.at ?? state.selection.to;
  const needsSpace = ({ state }: Editor, at: number) =>
    !!state.doc.textBetween(Math.max(0, at - 1), at, "\n", "x").trim();

  function show(turns: Turn[]): void {
    const current = own();
    if (!current) return;
    const words = turns.flatMap(({ words, isOver }) =>
      words
        .split(/\s+/)
        .filter(Boolean)
        .map((text) => ({ text, isOver })),
    );
    const at = KEY.getState(current.state)?.at ?? null;
    if (words.length === 0) {
      root.replaceChildren();
      if (at !== null) go({ at: null }, current.state.tr);
      return;
    }
    const place = placeIn(current);
    const start = needsSpace(current, place) ? " " : "";
    const known = root.children.length;
    while (root.children.length > words.length) root.lastElementChild!.remove();
    words.forEach(({ text, isOver }, i) => {
      let word = root.children[i] as HTMLElement | undefined;
      if (!word) {
        word = document.createElement("span");
        word.className = "live-word";
        word.style.animationDelay = `${(i - known) * STAGGER}ms`;
        root.append(word);
      }
      const shown = (i === 0 ? start : " ") + text;
      if (word.textContent !== shown) word.textContent = shown;
      word.classList.toggle("over", isOver);
    });
    if (at === null) go({ at: place }, current.state.tr);
    root.lastElementChild?.scrollIntoView({ block: "nearest" });
  }

  const writer: Writer = {
    write(text) {
      const current = own();
      if (!current) return missing(text);
      const at = placeIn(current);
      const written = (needsSpace(current, at) ? " " : "") + text;
      go({ said: [at, at + written.length] }, current.state.tr.insertText(written, at));
    },
    discard() {
      const current = own();
      if (!current) return;
      const { tr } = current.state;
      const said = KEY.getState(current.state)!.said.find();
      for (const { from, to } of said.sort((a, b) => b.from - a.from)) tr.delete(from, to);
      go("forget", tr);
    },
  };

  /** After this, what was written is the user's own text. */
  function end(): void {
    const current = own();
    if (current) go("forget", current.state.tr);
  }

  return { extension, show, writer, end };
}
