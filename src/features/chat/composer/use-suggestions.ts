import { h, shallowRef } from "vue";
import type { Editor, Range } from "@tiptap/core";
import {
  Brush,
  ChatRoundLine,
  Github,
  Command as CommandIcon,
  Globe,
  Hierarchy,
  Note,
  PlusMinus,
  Puzzle,
  Sparkle,
  TerminalSquare,
  type IconComponent,
} from "reicon-vue";
import FileIcon from "../../../ui/file-icons/FileIcon.vue";
import { useSuggestionMenu, type SuggestionItem } from "../../../ui/suggestions/use-suggestion-menu";
import AgentLogo from "../AgentLogo.vue";
import type { Command, Skill } from "../agents/agent";
import type { Mention } from "../conversation";
import { CLEAR_COMMAND, type ChatAction } from "./commands";
import type { ChipAttributes } from "./content";

interface Sources {
  actions: () => ChatAction[];
  findMentions: () => Promise<Mention[]>;
  findSkills: () => Promise<Skill[]>;
  /** Those of the agent that answers. */
  findCommands: () => Promise<Command[]>;
  agentName: () => string;
  clear: () => void;
}

const APP_ICONS: Record<string, IconComponent> = {
  draw: Brush,
  notes: Note,
  terminal: TerminalSquare,
  web: Globe,
  changes: PlusMinus,
};

/** How something of the app looks in the menu. */
function looksOf({
  kind,
  id,
  label,
  note = "",
  agent,
}: Mention): Pick<SuggestionItem, "group" | "icon" | "description"> {
  switch (kind) {
    case "chat":
      return {
        group: "Chats",
        icon: agent ? () => h(AgentLogo, { agent, size: 15 }) : ChatRoundLine,
        description: note,
      };
    case "terminal":
      return { group: "Terminals", icon: TerminalSquare, description: "" };
    case "drawing":
      return { group: "Drawings", icon: Hierarchy, description: "" };
    case "skill":
    case "projectSkill":
      return { group: "Skills", icon: Sparkle, description: "" };
    case "issue":
      return { group: "Issues", icon: Github, description: "" };
    case "app":
      return { group: "KrakenCode", icon: APP_ICONS[id] ?? Puzzle, description: note };
    case "passage":
      return { group: "Chats", icon: ChatRoundLine, description: "" }; // The menu offers none.
    case "server":
      return { group: "MCP servers", icon: Puzzle, description: note };
    case "file":
      return {
        group: "Files",
        icon: () => h(FileIcon, { name: label }),
        description: id.slice(0, -label.length).replace(/[\\/]$/, ""),
      };
  }
}

export function insertChip(editor: Editor, range: Range, attributes: ChipAttributes) {
  editor
    .chain()
    .focus()
    .insertContentAt(range, [
      { type: "mention", attrs: attributes },
      { type: "text", text: " " },
    ])
    .run();
}

/** The `@`, `/` and `$` menus of the message box. */
export function useSuggestions({ actions, findMentions, findSkills, findCommands, agentName, clear }: Sources) {
  const menu = useSuggestionMenu();
  const skillProblem = shallowRef<string | null>(null);
  const commandProblem = shallowRef<string | null>(null);

  async function commandItems(): Promise<SuggestionItem[]> {
    commandProblem.value = null;
    const commands = await findCommands().catch((reason) => {
      commandProblem.value = reason instanceof Error ? reason.message : String(reason);
      return [];
    });
    const run = (action: () => void) => (editor: Editor, range: Range) => {
      editor.chain().focus().deleteRange(range).run();
      action();
    };
    const appItems = [{ ...CLEAR_COMMAND, run: clear }, ...actions()].map(
      ({ leaves = false, ...action }: ChatAction) => ({
        ...action,
        leaves,
        id: `app-${action.name}`,
        label: action.name,
        group: leaves ? "Open" : "In the app",
        choose: run(action.run),
      }),
    );
    return [
      ...appItems.filter(({ leaves }) => !leaves),
      ...commands.map(({ id, description }) => ({
        id: `agent-${id}`,
        label: id,
        description,
        icon: CommandIcon,
        group: agentName(),
        choose: (editor: Editor, range: Range) =>
          insertChip(editor, range, {
            id,
            label: id,
            kind: "command",
            mentionSuggestionChar: "/",
          }),
      })),
      // Some agents list their skills as commands too, and the others do not tell them there.
      ...(await skillItems()).filter(({ label }) => !commands.some(({ id }) => id === label)),
      ...appItems.filter(({ leaves }) => leaves),
    ];
  }

  function mentionItem(mention: Mention, mentionSuggestionChar: "@" | "$"): SuggestionItem {
    const { kind, id, label, onlyWhenMatched } = mention;
    return {
      id: `${kind}-${id}`,
      label,
      ...looksOf(mention),
      onlyWhenMatched,
      labelOnly: kind === "chat",
      choose: (editor, range) => insertChip(editor, range, { id, label, kind, mentionSuggestionChar }),
    };
  }

  async function mentionItems(): Promise<SuggestionItem[]> {
    return (await findMentions()).map((mention) => mentionItem(mention, "@"));
  }

  async function skillItems(): Promise<SuggestionItem[]> {
    skillProblem.value = null;
    try {
      return (await findSkills()).map(({ id, description, path }) => ({
        ...mentionItem(path ? { kind: "projectSkill", id: path, label: id } : { kind: "skill", id, label: id }, "$"),
        description,
      }));
    } catch (reason) {
      skillProblem.value = reason instanceof Error ? reason.message : String(reason);
      return [];
    }
  }

  return {
    ...menu,
    /** Why there are no skills to choose from. */
    skillProblem,
    /** Why there are no commands of the agent. */
    commandProblem,
    options: [
      menu.optionsFor("@", mentionItems),
      menu.optionsFor("$", skillItems),
      // A command is the first thing in a message, so a path can hold slashes.
      {
        // Every command shows, as the agents themselves show them.
        ...menu.optionsFor("/", commandItems, Number.POSITIVE_INFINITY),
        allow: ({ range }: { range: Range }) => range.from === 1,
      },
    ],
  };
}
