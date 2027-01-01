import { invoke } from "@tauri-apps/api/core";

/** The typed edge to `src-tauri/src/hello.rs`. */

export interface Person {
  name: string;
  email: string;
}

export const helloApi = {
  /** `canSignIn` is false in a build that was made without the sign-in. */
  read: () => invoke<{ canSignIn: boolean; person: Person | null }>("hello_read"),
  /** Opens the browser and waits for the user. */
  signIn: () => invoke<Person>("hello_sign_in"),
  cancel: () => invoke<void>("hello_cancel"),
  signOut: () => invoke<void>("hello_sign_out"),
};
