import type { InjectionKey, Ref } from "vue";

/** Whether the space of the right sidebar that a view is in can be seen. Spaces stay alive while they cannot. */
export const PAGE_SHOWN: InjectionKey<Readonly<Ref<boolean>>> = Symbol("page shown");
