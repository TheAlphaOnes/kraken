import { Extension, type Editor } from "@tiptap/core";
import { closeHistory } from "@tiptap/pm/history";
import type { Slice } from "@tiptap/pm/model";
import { AllSelection, Plugin, PluginKey, TextSelection, type Transaction } from "@tiptap/pm/state";
import { CellSelection } from "@tiptap/pm/tables";
import { Decoration, DecorationSet } from "@tiptap/pm/view";
import type { Turn, Writer } from "./voice-store";
import "./live-words.css";

interface State {
  /** Where the words stand. Null while there are none, and then the next ones come to the cursor. */
  at: number | null;
  /** What this dictation wrote. */
  said: DecorationSet;
  /** The selection that it replaced, so that Discard brings it back. */
  gone: { at: number; slice: Slice } | null;
  /** Nothing else has changed the text since it wrote, so what comes next is the same step of undo. */
  runsOn: boolean;
}

type Step = { at: number | null } | { said: [from: number, to: number]; gone?: State["gone"]; end?: number } | "forget";

const KEY = new PluginKey<State>("live-words");
/** Between words that arrive together, so that they still come one by one. */
const STAGGER = 45;

/**
 * Shows what the user says in a text field while they speak. These words are
 * not in its text yet: they change until the sentence is over, and then its
 * clean text takes their place. `missing` takes the text when the field is gone.
 *
 * A document, such as the scratchpad, is more than a message: there a selection
 * is replaced, the text after gets its space, and one undo takes back a dictation.
 */
export function createLiveWords(missing: (text: string) => void | Promise<void>, { isDocument = false } = {}) {
  const root = document.createElement("span");
  root.className = "live-words";
  root.contentEditable = "false";
  let editor: Editor | null = null;

  const plugin = new Plugin<State>({
    key: KEY,
    state: {
      init: () => ({ at: null, said: DecorationSet.empty, gone: null, runsOn: false }),
      apply(tr, { at, said, gone, runsOn }) {
        const step = tr.getMeta(KEY) as Step | undefined;
        // Not what an extension adds by itself, such as the empty line at the end.
        const isForeign = tr.docChanged && !tr.getMeta("appendedTransaction") && tr.getMeta("addToHistory") !== false;
        const next: State = {
          at: at === null ? null : tr.mapping.map(at),
          said: said.map(tr.mapping, tr.doc),
          gone: gone && { ...gone, at: tr.mapping.map(gone.at, -1) },
          runsOn: runsOn && !isForeign,
        };
        if (step === "forget") Object.assign(next, { said: DecorationSet.empty, gone: null, runsOn: false });
        else if (step && "at" in step) next.at = step.at;
        else if (step) {
          next.said = next.said.add(tr.doc, [Decoration.inline(...step.said, { class: "said" })]);
          next.gone = step.gone ?? next.gone;
          if (next.at !== null) next.at = step.end ?? next.at;
          next.runsOn = true;
        }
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

  function writeInDocument(current: Editor, text: string): void {
    const { state } = current;
    const { said, runsOn } = KEY.getState(state)!;
    const { tr, selection } = state;
    let at = placeIn(current);
    // Only what was selected when the dictation began. Cells of a table stay, because their text is not one range.
    const replaces =
      said.find().length === 0 && !selection.empty && selection.to === at && !(selection instanceof CellSelection);
    let gone: State["gone"] = null;
    if (replaces) {
      // All of it, without the frame of the document.
      const range =
        selection instanceof AllSelection ? TextSelection.between(selection.$from, selection.$to) : selection;
      gone = { at: range.from, slice: state.doc.slice(range.from, range.to) };
      tr.delete(range.from, range.to);
      at = tr.mapping.map(range.from, -1);
    }
    // Between blocks, such as behind a picture: at the end of the line before, or else in a new one.
    const $at = tr.doc.resolve(at);
    if (!$at.parent.inlineContent) {
      if ($at.nodeBefore?.isTextblock) at--;
      else tr.insert(at++, state.schema.nodes.paragraph.create());
    }
    const { doc } = tr;
    const before = doc.textBetween(Math.max(0, at - 1), at, "\n", "x");
    const after = doc.textBetween(at, Math.min(doc.content.size, at + 1), "\n", "\n");
    const written = (before.trim() ? " " : "") + text + (/^[\p{L}\p{N}\p{Ps}\p{Pi}]/u.test(after) ? " " : "");
    tr.insertText(written, at);
    // The history joins what has the same “composition”, however long the pause between.
    tr.setMeta("composition", "voice");
    if (!runsOn) closeHistory(tr);
    go({ said: [at, at + written.length], gone, end: at + written.length }, tr);
  }

  const writer: Writer = {
    write(text) {
      const current = own();
      if (!current) return missing(text);
      if (isDocument) return writeInDocument(current, text);
      const at = placeIn(current);
      const written = (needsSpace(current, at) ? " " : "") + text;
      go({ said: [at, at + written.length] }, current.state.tr.insertText(written, at));
    },
    discard() {
      const current = own();
      if (!current) return;
      const { tr } = current.state;
      const { said, gone } = KEY.getState(current.state)!;
      for (const { from, to } of said.find().sort((a, b) => b.from - a.from)) tr.delete(from, to);
      if (gone) {
        const { slice } = gone;
        const at = tr.mapping.map(gone.at, -1);
        // A picture comes back in place of the line that was made for the words.
        const isWhole = !slice.openStart && !slice.openEnd && tr.doc.nodeAt(at)?.content.size === 0;
        if (isWhole) tr.replaceWith(at, at + 2, slice.content);
        else tr.replaceRange(at, at, slice);
      }
      go("forget", tr);
    },
  };

  /** After this, what was written is the user's own text. */
  function end(): void {
    const current = own();
    if (!current) return;
    // Else what the user types next would be taken back with it.
    go("forget", isDocument ? closeHistory(current.state.tr) : current.state.tr);
  }

  return { extension, show, writer, end };
}
