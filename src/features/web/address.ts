import type { SearchEngine } from "../../lib/settings";

const LOCAL =
  /^(localhost|[\w-]+\.localhost|127(\.\d+){3}|0\.0\.0\.0|\[::1\]|(10|192\.168|172\.(1[6-9]|2\d|3[01]))(\.\d+){2,3})(?=[:/?#]|$)/i;

/** What the user typed, as an address: a page, the port of a local server, or words to search for. */
export function toAddress(text: string, engine: SearchEngine): string | null {
  const typed = text.trim();
  if (!typed) return null;
  if (/^https?:\/\//i.test(typed)) return URL.canParse(typed) ? typed : search(typed, engine);
  if (/^(:\d{2,5}|\d{4,5})([/?#]|$)/.test(typed)) return `http://localhost:${typed.replace(/^:/, "")}`;
  // A local server has no certificate.
  if (LOCAL.test(typed)) return `http://${typed}`;
  const isPage = !/\s/.test(typed) && /^[^/?#@]+\.[a-z\d-]{2,}(:\d+)?([/?#]|$)/i.test(typed);
  return isPage && URL.canParse(`https://${typed}`) ? `https://${typed}` : search(typed, engine);
}

const SEARCHES: Record<SearchEngine, string> = {
  duckduckgo: "https://duckduckgo.com/?q=",
  google: "https://www.google.com/search?q=",
  bing: "https://www.bing.com/search?q=",
  brave: "https://search.brave.com/search?q=",
};

const search = (words: string, engine: SearchEngine) => SEARCHES[engine] + encodeURIComponent(words);

/** Without what every address has. */
export const shortAddress = (url: string) => url.replace(/^https?:\/\/(www\.)?/, "").replace(/\/$/, "");
