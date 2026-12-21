import { StateEffect, StateField, type Extension, type Range } from "@codemirror/state";
import { Decoration, EditorView, ViewPlugin, type DecorationSet } from "@codemirror/view";
import { highlight } from "../../lib/highlight";

/** Shiki reads the whole file each time, so a larger one stays plain. */
const MOST_CHARACTERS = 100_000;
const DELAY = 120;

const setColors = StateEffect.define<DecorationSet>();

const colors = StateField.define<DecorationSet>({
  create: () => Decoration.none,
  update(current, transaction) {
    let next = current.map(transaction.changes);
    for (const effect of transaction.effects) if (effect.is(setColors)) next = effect.value;
    return next;
  },
  provide: (field) => EditorView.decorations.from(field),
});

/** Colors for the languages that the editor has no parser for. */
export function shikiColors(language: string): Extension {
  const painter = ViewPlugin.define((view) => {
    let timer: number | undefined;
    let isGone = false;

    async function paint() {
      const { doc } = view.state;
      if (doc.length > MOST_CHARACTERS) return;
      const lines = await highlight(doc.toString(), language);
      if (isGone || !lines || view.state.doc !== doc) return; // Newer text paints itself.
      const ranges: Range<Decoration>[] = [];
      for (const { content, offset, color } of lines.flat()) {
        if (!color || !content.trim()) continue;
        ranges.push(
          Decoration.mark({ attributes: { style: `color: ${color}` } }).range(offset, offset + content.length),
        );
      }
      view.dispatch({ effects: setColors.of(Decoration.set(ranges)) });
    }
    function paintSoon(delay: number) {
      window.clearTimeout(timer);
      timer = window.setTimeout(() => {
        // Code without colors can still be edited.
        paint().catch((reason) => console.error("Could not color the code.", reason));
      }, delay);
    }

    paintSoon(0);
    return {
      update: (update) => {
        if (update.docChanged) paintSoon(DELAY);
      },
      destroy: () => {
        isGone = true;
        window.clearTimeout(timer);
      },
    };
  });
  return [colors, painter];
}
