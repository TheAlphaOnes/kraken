---
paths:
  - "src/**/*.{vue,ts}"
---

# Vue and TypeScript rules

Source: `vue-best-practices` skill.

- Use `<script setup lang="ts">`. SFC order: script, template, style.
- Use `shallowRef` for primitives and opaque objects, `ref` for replaced objects that need deep reactivity, `reactive` for objects mutated in place.
- Derive with `computed`, and keep it pure. Use watchers only for side effects, and clean up async work with `onCleanup`.
- Type contracts with `defineProps<T>()` and `defineEmits<T>()`. Destructure props directly; pass them to `watch` through a getter.
- Props down, events up. Use `defineModel` for true two-way bindings.
- Use provide/inject with a typed `InjectionKey` only when components between would just relay the value.
- Use `useTemplateRef` for DOM refs.
- `v-for` needs a stable key, never the index. Never put `v-if` and `v-for` on one element.
- Never use `v-html` on unsanitized content. Model output, file content and terminal output are untrusted.
- Use `<style scoped>` with class selectors. Global CSS lives only in `src/styles/`.
- State that several components share, or that outlives its view, goes in a Pinia setup store: `<name>-store.ts` in its feature, `use<Name>Store`. No such state at the top level of a module, except a private cache in `src/lib` or `src/ui`. State of one component stays in it.
- Take state out of a store with `storeToRefs`, and actions directly. Keep large objects, such as editor states, inside the store and return a `computed` of them.
- Extract a composable when it owns a substantial stateful workflow. Keep simple local state in the component.
- Components do not call `invoke` directly. Each feature wraps its Tauri commands in one typed API file.
