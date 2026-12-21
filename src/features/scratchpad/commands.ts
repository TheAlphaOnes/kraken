import type { Editor, Range } from "@tiptap/core";
import {
  Add,
  Code,
  Grid,
  Hashtag,
  Image,
  List,
  ListCheck,
  Minus,
  QuoteUp,
  Smallcaps,
  TextalignLeft,
  Text,
  type IconComponent,
} from "reicon-vue";
import type { SuggestionItem } from "../../ui/suggestions/use-suggestion-menu";

type Chain = ReturnType<Editor["chain"]>;

const BLOCKS: [label: string, icon: IconComponent, group: string, apply: (chain: Chain) => Chain][] = [
  ["Text", TextalignLeft, "Text", (chain) => chain.setParagraph()],
  ["Large heading", Text, "Text", (chain) => chain.setHeading({ level: 1 })],
  ["Small heading", Smallcaps, "Text", (chain) => chain.setHeading({ level: 2 })],
  ["To-do list", ListCheck, "Lists", (chain) => chain.toggleTaskList()],
  ["List", List, "Lists", (chain) => chain.toggleBulletList()],
  ["Numbered list", Hashtag, "Lists", (chain) => chain.toggleOrderedList()],
  ["Code", Code, "Blocks", (chain) => chain.setCodeBlock()],
  ["Quote", QuoteUp, "Blocks", (chain) => chain.setBlockquote()],
  ["Table", Grid, "Blocks", (chain) => chain.insertTable({ rows: 3, cols: 2, withHeaderRow: true })],
  ["Line", Minus, "Blocks", (chain) => chain.setHorizontalRule()],
];

const TABLE_CHANGES: typeof BLOCKS = [
  ["Add row", Add, "Table", (chain) => chain.addRowAfter()],
  ["Add column", Add, "Table", (chain) => chain.addColumnAfter()],
  ["Delete row", Minus, "Table", (chain) => chain.deleteRow()],
  ["Delete column", Minus, "Table", (chain) => chain.deleteColumn()],
  ["Delete table", Minus, "Table", (chain) => chain.deleteTable()],
];

/** What a slash offers in the notes. */
export function blockCommands(isInTable: boolean, pickPicture: () => void): SuggestionItem[] {
  const blocks = (isInTable ? [...TABLE_CHANGES, ...BLOCKS] : BLOCKS).map(
    ([label, icon, group, apply]): SuggestionItem => ({
      id: label,
      label,
      icon,
      group,
      description: "",
      choose: (editor: Editor, range: Range) => {
        apply(editor.chain().focus().deleteRange(range)).run();
      },
    }),
  );
  return [
    ...blocks,
    {
      id: "Picture",
      label: "Picture",
      icon: Image,
      group: "Blocks",
      description: "",
      choose: (editor, range) => {
        editor.chain().focus().deleteRange(range).run();
        pickPicture();
      },
    },
  ];
}
