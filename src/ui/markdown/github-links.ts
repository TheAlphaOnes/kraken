import type { Component, InjectionKey } from "vue";

/** What an address on GitHub is about. */
export interface GithubLink {
  url: string;
  /** With its owner. */
  repository: string;
  kind: "pullRequest" | "issue" | "commit" | "run" | "file" | "repository";
  /** Of a pull request, an issue or a run. */
  number: number | null;
  /** In place of the address, when the agent gave no words. */
  label: string;
}

/** The app knows more about a link than the text does. */
export interface GithubHelp {
  /** Shows what it is, under the pointer. It gets `link`, and `anchor`, the element. */
  card: Component;
  /** False when the app cannot show it, so that the browser does. */
  open: (link: GithubLink) => Promise<boolean>;
}
export const GITHUB_HELP: InjectionKey<GithubHelp> = Symbol("github help");

/** What stands first in an address of GitHub that is no owner. */
const PAGES = new Set(
  "about apps features login marketplace notifications orgs pricing search settings sponsors topics".split(" "),
);

export function githubLink(address: string): GithubLink | null {
  const url = URL.canParse(address) ? new URL(address) : null;
  if (!url || url.protocol !== "https:" || !/^(www\.)?github\.com$/.test(url.hostname)) return null;
  const [owner, name, part, id, more] = url.pathname.split("/").filter(Boolean);
  if (!owner || !name || PAGES.has(owner)) return null;
  const repository = `${owner}/${name.replace(/\.git$/, "")}`;
  const make = (kind: GithubLink["kind"], label: string, number: number | null = null): GithubLink => ({
    url: address,
    repository,
    kind,
    number,
    label,
  });
  const isNumber = (text = "") => /^\d{1,12}$/.test(text);
  if (part === "pull" && isNumber(id)) return make("pullRequest", `${name}#${id}`, Number(id));
  if (part === "issues" && isNumber(id)) return make("issue", `${name}#${id}`, Number(id));
  if (part === "commit" && /^[\da-f]{7,40}$/i.test(id ?? "")) return make("commit", id.slice(0, 7));
  if (part === "actions" && id === "runs" && isNumber(more)) return make("run", `Run ${more}`, Number(more));
  if (part === "blob") return make("file", url.pathname.split("/").pop() ?? name);
  return part
    ? make("repository", `${repository}/${[part, id].filter(Boolean).join("/")}`)
    : make("repository", repository);
}
