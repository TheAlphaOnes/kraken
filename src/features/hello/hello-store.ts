import { defineStore } from "pinia";
import { computed, shallowRef } from "vue";
import { helloApi, type Person } from "./api";

const GREETED_KEY = "kraken.greeted";

/** Who the user is, when they want to tell us. Nothing else in the app asks for it. */
export const useHelloStore = defineStore("hello", () => {
  const canSignIn = shallowRef(false);
  const person = shallowRef<Person | null>(null);
  /** The user answered the page, also with “Not now”. It never comes back by itself. */
  const isGreeted = shallowRef(localStorage.getItem(GREETED_KEY) !== null);
  const isSigningIn = shallowRef(false);
  const problem = shallowRef("");
  /** The code that the website asks the user to approve. */
  const code = shallowRef("");
  const isAsking = computed(() => canSignIn.value && !person.value && !isGreeted.value);
  let turn = 0;
  let stopCode: (() => void) | null = null;

  async function load(): Promise<void> {
    try {
      const hello = await helloApi.read();
      canSignIn.value = hello.canSignIn;
      person.value = hello.person;
      stopCode ??= await helloApi.onCode((next) => {
        if (isSigningIn.value) code.value = next;
      });
    } catch (reason) {
      problem.value = String(reason);
    }
  }

  function skip(): void {
    cancel();
    isGreeted.value = true;
    localStorage.setItem(GREETED_KEY, "yes");
  }

  async function signIn(): Promise<void> {
    const mine = ++turn;
    isSigningIn.value = true;
    problem.value = "";
    code.value = "";
    try {
      person.value = await helloApi.signIn();
      isGreeted.value = true;
      localStorage.setItem(GREETED_KEY, "yes");
    } catch (reason) {
      // One that the user cancelled says nothing.
      if (mine === turn) problem.value = String(reason);
    } finally {
      if (mine === turn) {
        isSigningIn.value = false;
        code.value = "";
      }
    }
  }

  function cancel(): void {
    if (!isSigningIn.value) return;
    turn++;
    isSigningIn.value = false;
    code.value = "";
    void helloApi.cancel();
  }

  async function signOut(): Promise<void> {
    try {
      await helloApi.signOut();
      person.value = null;
      problem.value = "";
    } catch (reason) {
      problem.value = String(reason);
    }
  }

  return { canSignIn, person, isGreeted, isSigningIn, problem, code, isAsking, load, skip, signIn, cancel, signOut };
});
