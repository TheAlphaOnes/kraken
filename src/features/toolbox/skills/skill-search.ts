import { computed, shallowRef, watch, type Ref } from "vue";
import { skillsApi, type ListedSkill } from "./skills-api";
import { textOf } from "./skills-store";

/** The site refuses less. */
export const SHORTEST = 2;
/** Until the user stops writing. */
const PAUSE = 200;

/** What skills.sh finds for the words of a search field. */
export function useSkillSearch(words: Readonly<Ref<string>>) {
  const found = shallowRef<ListedSkill[]>([]);
  /** The words that `found` is for. */
  const foundFor = shallowRef("");
  const searchProblem = shallowRef("");

  watch(words, (wanted, _, onCleanup) => {
    // An answer that comes after the next question is for nobody.
    let isOld = false;
    searchProblem.value = "";
    const timer = setTimeout(async () => {
      try {
        const answer = await skillsApi.search(wanted);
        if (!isOld) found.value = answer;
      } catch (reason) {
        if (!isOld) [found.value, searchProblem.value] = [[], textOf(reason)];
      }
      if (!isOld) foundFor.value = wanted;
    }, PAUSE);
    onCleanup(() => {
      isOld = true;
      clearTimeout(timer);
    });
    if (wanted.length < SHORTEST) clearTimeout(timer);
  });

  const isSearching = computed(() => words.value.length >= SHORTEST && foundFor.value !== words.value);
  return { found, searchProblem, isSearching };
}
