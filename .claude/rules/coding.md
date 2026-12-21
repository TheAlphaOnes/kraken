# Coding rules

Source: `coding-guidelines` skill.

## Working

- State assumptions. If two readings of a request lead to different work, ask.
- Write the minimum code that solves the problem. No speculative features, options or abstractions.
- Every changed line traces to the request. Report unrelated problems; do not fix them silently.
- Remove imports, variables and files that your change made unused.
- Set a check for each step, and run it.

## Structure

```
src/
├── app/         entry, routes, wiring
├── features/    one folder per feature
├── ui/          shared components, no business meaning
├── lib/         general helpers, one topic per file
└── styles/      tokens and global CSS
```

- Create a folder when its first real file needs it.
- Imports go one way: `app` → `features` → `ui`, `lib`. One feature does not import another feature's internals.
- Keep code private to its feature until a second feature needs it. Then move it and delete the old copy.
- Keep business rules free of Vue, Tauri and network imports.
- No `utils`, `helpers`, `common` or `misc` files. Name the topic.

## Quality

- Search for an existing function, component, type or constant before you add one.
- Each rule, type and config value is defined once.
- Split a file by reasons to change, not by line count.
- Make invalid states impossible in types. Validate outside data once, at the boundary.
- Never swallow an error. Handle it where something useful can be done, and tell the user.
- Comments explain why, not what.
- Give a reason for each new dependency.
- Test behavior through the public surface.
