import { computed, shallowRef, type Component } from "vue";
import type { Editor, Range } from "@tiptap/core";
import type { SuggestionOptions, SuggestionProps } from "@tiptap/suggestion";

export interface SuggestionItem {
  id: string;
  label: string;
  description: string;
  icon: Component;
  group: string;
  /** Shown only once the user types letters that match. */
  onlyWhenMatched?: boolean;
  /** Typing matches only `label`, never `description`. */
  labelOnly?: boolean;
  choose: (editor: Editor, range: Range) => void;
}

const MOST_SHOWN = 50;

/** Names that start with the text come first in their group. Descriptions count too, unless `labelOnly`. */
function search(items: SuggestionItem[], query: string, limit: number): SuggestionItem[] {
  const wanted = query.toLowerCase();
  const hasQuery = query.trim().length > 0;
  const groups = [...new Set(items.map(({ group }) => group))];
  const rank = ({ label, description, onlyWhenMatched, labelOnly }: SuggestionItem) => {
    if (onlyWhenMatched && !hasQuery) return 3;
    const at = label.toLowerCase().indexOf(wanted);
    if (at >= 0) return Math.min(at, 1);
    if (labelOnly) return 3;
    return description.toLowerCase().includes(wanted) ? 2 : 3;
  };
  return items
    .map((item) => ({ item, rank: rank(item), group: groups.indexOf(item.group) }))
    .filter((found) => found.rank < 3)
    .sort((a, b) => a.group - b.group || a.rank - b.rank)
    .slice(0, limit)
    .map(({ item }) => item);
}

/** The state of a menu that a typed character opens. The editor keeps the focus. */
export function useSuggestionMenu() {
  const current = shallowRef<SuggestionProps<SuggestionItem> | null>(null);
  const activeIndex = shallowRef(0);
  const items = computed(() => current.value?.items ?? []);

  function handleKey(event: KeyboardEvent): boolean {
    const count = items.value.length;
    const step = event.key === "ArrowDown" ? 1 : event.key === "ArrowUp" ? -1 : 0;
    if (step !== 0 && count > 0) {
      activeIndex.value = (activeIndex.value + step + count) % count;
      return true;
    }
    if (event.key !== "Enter" && event.key !== "Tab") return false;
    const item = items.value[activeIndex.value];
    if (!item) return false;
    choose(item);
    return true;
  }

  function choose(item: SuggestionItem) {
    current.value?.command(item);
  }

  function optionsFor(
    char: string,
    load: () => SuggestionItem[] | Promise<SuggestionItem[]>,
    /** Long lists, such as the files of a project, are cut. */
    limit = MOST_SHOWN,
    // The mention node types its choice as plain attributes. Ours does more.
  ): Omit<SuggestionOptions<SuggestionItem, any>, "editor"> {
    return {
      char,
      items: async ({ query }) => search(await load(), query, limit),
      command: ({ editor, range, props }) => props.choose(editor, range),
      render: () => ({
        onStart: (props) => {
          current.value = props;
          activeIndex.value = 0;
        },
        onUpdate: (props) => {
          if (props.query !== current.value?.query) activeIndex.value = 0;
          current.value = props;
        },
        onKeyDown: ({ event }) => handleKey(event),
        onExit: () => {
          current.value = null;
        },
      }),
    };
  }

  return {
    items,
    activeIndex,
    isOpen: computed(() => current.value !== null),
    /** What was typed after the character. */
    query: computed(() => current.value?.query ?? ""),
    /** The character that opened the menu. */
    trigger: computed(() => current.value?.text.slice(0, 1) ?? null),
    /** Where the character is in the window. */
    place: computed(() => current.value?.clientRect?.() ?? null),
    choose,
    optionsFor,
  };
}
