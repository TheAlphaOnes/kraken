import type { InjectionKey } from "vue";

/** Opens another chat by id when the user clicks its pill in a sent message. */
export const OPEN_CHAT: InjectionKey<(id: string) => void> = Symbol("open chat");
