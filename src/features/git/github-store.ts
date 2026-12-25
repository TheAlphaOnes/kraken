import { openUrl } from "@tauri-apps/plugin-opener";
import { defineStore, storeToRefs } from "pinia";
import { computed, shallowRef, watch } from "vue";
import { useGitStore } from "../project/git-store";
import { useProjectStore } from "../project/project-store";
import { useTerminalsStore } from "../terminal/terminals-store";
import { githubOf, type Hub, type Listed } from "./github-api";
import { useSyncStore } from "./sync-store";

const MINUTE = 60_000;
const LONGEST_WAIT = 15 * MINUTE;

/** The pull request of the open branch, and what the user needs to work with GitHub. */
export const useGithubStore = defineStore("github", () => {
  const { folder } = storeToRefs(useProjectStore());
  const { head } = storeToRefs(useGitStore());
  const { sync } = storeToRefs(useSyncStore());
  const terminals = useTerminalsStore();

  /** Null until GitHub has answered. */
  const hub = shallowRef<Hub | null>(null);
  const pullRequest = computed(() => (hub.value?.type === "ready" ? hub.value.pullRequest : null));
  const issues = shallowRef<Listed[]>([]);
  /** Why GitHub could not be asked the last time. */
  const problem = shallowRef("");
  const isLooking = shallowRef(false);

  /** What the answer depends on, apart from time. */
  const subject = computed(() =>
    folder.value && head.value && sync.value
      ? [folder.value, head.value.branch, sync.value.remote, sync.value.isPublished, sync.value.ahead].join("\n")
      : null,
  );

  let nextAt = 0;
  let failures = 0;
  async function look(): Promise<void> {
    const place = folder.value;
    const asked = subject.value;
    if (!place || !asked) return;
    nextAt = Date.now() + LONGEST_WAIT;
    isLooking.value = true;
    try {
      const found = await githubOf(place).look();
      if (asked !== subject.value) return;
      hub.value = found;
      problem.value = "";
      failures = 0;
    } catch (reason) {
      if (asked !== subject.value) return;
      failures++;
      problem.value = String(reason);
    } finally {
      if (asked === subject.value) isLooking.value = false;
    }
    const isRunning = pullRequest.value?.checks.some(({ state }) => state === "running");
    nextAt = Date.now() + Math.min(LONGEST_WAIT, (isRunning ? 1 : 3) * MINUTE * 2 ** failures);
  }

  watch([folder, () => head.value?.branch], () => ([hub.value, problem.value] = [null, ""]), { flush: "sync" });
  watch(subject, look, { immediate: true });
  const lookWhenDue = () => document.hasFocus() && Date.now() >= nextAt && void look();
  window.setInterval(lookWhenDue, MINUTE / 4);
  // The user comes back from the page of GitHub, or from a terminal where they signed in.
  window.addEventListener("focus", () => {
    if (hub.value && (hub.value.type !== "elsewhere" || !sync.value?.remote)) void look();
  });

  // For the mentions in a message, which cannot wait for them.
  watch([folder, () => hub.value?.type], async ([place, type]) => {
    if (type !== "ready" || !place) return void (issues.value = []);
    const found = await githubOf(place)
      .issues()
      .catch((reason) => {
        console.warn("Could not list the issues.", reason);
        return [];
      });
    if (place === folder.value) issues.value = found;
  });

  /** Opens the page to get the program, or writes the command in a terminal for the user. */
  async function setUp(): Promise<void> {
    if (hub.value?.type === "signedOut") terminals.request(hub.value.command);
    else if (hub.value?.type !== "missing") return;
    else if (hub.value.command) terminals.request(hub.value.command);
    else await openUrl(hub.value.url);
  }

  /** What GitHub or another service tells is not trusted. */
  async function openPage(url: string): Promise<void> {
    if (/^https:\/\//i.test(url)) await openUrl(url);
  }

  return { hub, pullRequest, issues, problem, isLooking, look, setUp, openPage };
});
