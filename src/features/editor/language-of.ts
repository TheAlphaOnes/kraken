import type { Extension, Text } from "@codemirror/state";
import { LanguageDescription } from "@codemirror/language";
import { languages } from "@codemirror/language-data";
import { shikiColors } from "./shiki-colors";

/**
 * Names that the editor's own list does not know, or gets wrong.
 * `editor` languages also fold and indent. `shiki` ones only have colors.
 */
const RULES: readonly (readonly [RegExp, { editor: string } | { shiki: string }])[] = [
  [/^\.env(\..+)?$|\.env$/, { shiki: "dotenv" }],
  [/^(tsconfig|jsconfig)(\..+)?\.json$|^\.(eslintrc|swcrc|babelrc)(\.json)?$|\.(jsonc|code-workspace)$|^bun\.lock$/, { shiki: "jsonc" }],
  [/^\.prettierrc$|^(composer|flake|deno)\.lock$|\.(webmanifest|geojson|importmap|jsonl|ndjson)$/, { editor: "JSON" }],
  [/^(cargo|uv|poetry|pdm)\.lock$/, { editor: "TOML" }],
  [/^yarn\.lock$|^\.clang-format$/, { editor: "YAML" }],
  [/^\.[a-z]+ignore$|^\.(npmrc|yarnrc|editorconfig|gitattributes|gitmodules|gitconfig|curlrc|wgetrc)$|^requirements.*\.txt$|\.(conf|cfg|config|service)$/, { editor: "Properties files" }],
  [/^\.(zshrc|zshenv|zprofile|bashrc|bash_profile|profile|envrc|aliases)$|\.(zsh|command)$/, { editor: "Shell" }],
  [/^(dockerfile|containerfile)(\..+)?$|\.dockerfile$/, { editor: "Dockerfile" }],
  [/^(podfile|vagrantfile|fastfile|appfile|brewfile|guardfile)$|\.(gemspec|podspec|rake)$/, { editor: "Ruby" }],
  [/\.(plist|xaml|csproj|fsproj|vbproj|props|targets|storyboard|xib|rss|atom|entitlements|iml)$/, { editor: "XML" }],
  [/\.(mdc|mdown)$/, { editor: "Markdown" }],
  [/^(gnu)?makefile$|\.mk$/, { shiki: "make" }],
  [/^\.?justfile$/, { shiki: "just" }],
  [/^codeowners$/, { shiki: "codeowners" }],
  [/\.exs?$/, { shiki: "elixir" }],
  [/\.(vert|frag|geom|comp)$/, { shiki: "glsl" }],
  [/\.sol$/, { shiki: "solidity" }],
  [/\.(bat|cmd)$/, { shiki: "bat" }],
  [/\.(ejs|erb)$/, { shiki: "erb" }],
  [/\.(res|rescript)$/, { editor: "OCaml" }],
  [/\.tf(vars|state)?$/, { shiki: "terraform" }],
  [/\.(txt|text)$/, { editor: "" }], // Not LaTeX.
];

const SCRIPTS: readonly (readonly [RegExp, string])[] = [
  [/\b(ba|z|k|da)?sh\b/, "Shell"],
  [/\b(node|bun|deno)\b/, "JavaScript"],
  [/\bpython/, "Python"],
  [/\bruby\b/, "Ruby"],
  [/\bperl\b/, "Perl"],
];

async function editorLanguage(name: string): Promise<Extension | null> {
  if (name === "Markdown") {
    const { markdown, markdownLanguage } = await import("@codemirror/lang-markdown");
    return markdown({ base: markdownLanguage, codeLanguages: languages });
  }
  const description = languages.find((language) => language.name === name);
  return description ? description.load() : null;
}

export const isMarkdown = (path: string): boolean => /\.(md|mdx|mdc|markdown|mdown|mkd)$/i.test(path);

/** Colors, folding and indentation for a file. Null for plain text. */
export async function languageOf(fileName: string, doc: Text): Promise<Extension | null> {
  const name = fileName.toLowerCase();
  const rule = RULES.find(([pattern]) => pattern.test(name))?.[1];
  if (rule) return "shiki" in rule ? shikiColors(rule.shiki) : editorLanguage(rule.editor);

  const known = LanguageDescription.matchFilename(languages, fileName);
  if (known) return editorLanguage(known.name);

  const firstLine = doc.line(1).text;
  const script = firstLine.startsWith("#!") && SCRIPTS.find(([pattern]) => pattern.test(firstLine));
  if (script) return editorLanguage(script[1]);

  // Shiki names most of its languages after the ending of their files.
  const ending = name.slice(name.lastIndexOf(".") + 1);
  return ending === name ? null : shikiColors(ending);
}
