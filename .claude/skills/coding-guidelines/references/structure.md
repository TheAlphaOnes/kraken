# Structuring a Codebase

Contents: choosing a layout · where code belongs · module boundaries · shared code · packages · growing a structure · warning signs

Use the names the project or framework already uses. The folder names below are placeholders. The boundaries are what matter.

## Choosing a layout

Match the structure to the size of the project.

**Small** (a script, a tool, a few screens): a flat folder with well-named files. Folders that hold one file add navigation and nothing else.

**Medium** (most apps): group by feature, with a small shared area.

```
src/
├── app/            entry points, routes, wiring. Thin.
├── features/
│   └── booking/
│       ├── components/     UI only this feature uses
│       ├── booking.ts      business rules, no framework imports
│       ├── booking-api.ts  data access for this feature
│       └── index.ts        what other modules may use
├── ui/             the shared component system
└── lib/            small general helpers, one topic per file
```

**Large** (several apps or teams): the same shape, with stable shared parts promoted to packages.

Why feature first: grouping by type (`components/`, `hooks/`, `services/`) scatters one feature over many folders. Grouping by feature means a change stays in one folder, and removing the feature means deleting it.

## Where code belongs

Ask in order and stop at the first yes.

1. Does only one file use it? Keep it in that file.
2. Does only one feature use it? Put it in that feature.
3. Is it a visual piece with no business meaning? Put it in the shared UI.
4. Is it a general helper with no business meaning? Put it in `lib`, in a file named for its topic.
5. Is it a business rule several features need? Give that concept its own module. Don't hide it in `lib`.

## Module boundaries

```
app  →  features  →  shared (ui, lib)
```

- Imports go left to right only. If shared code needs something from a feature, pass it in as an argument, or move the shared part down.
- When two features need each other, either a third concept is hiding between them and should be extracted, or they are really one feature, or the layer above should coordinate them.
- Export only what others need. Everything else is free to change.
- Be careful with index files that re-export everything. They can hide circular imports and slow builds. A module's entry file should list a deliberate public surface.
- Enforce important boundaries with a lint rule when the project has one available. Rules kept only in memory decay.

Inside a feature, separate three concerns:

| Concern | Knows about | Does not know about |
| --- | --- | --- |
| Presentation | What to show, user events | SQL, HTTP details, business formulas |
| Business logic | Rules, calculations, decisions | UI framework, transport, storage |
| Data access | APIs, storage, external formats | How data is displayed |

A small feature can hold these in one or two files. The separation is about dependencies, not file count.

## Shared code

Moving code to a shared place is a promise that many callers can rely on it. Before you move it:

- There are at least two real callers.
- They need the same concept, not just similar lines.
- It can be described without naming a feature.

Then remove the old copies in the same change. A shared version beside surviving copies is worse than no shared version.

Keep one topic per file: `dates`, `currency`, `strings`. `utils` tells a reader nothing, so nobody finds what is in it, and they write it again.

## Packages

A package adds versioning, build setup, and friction. Create one when at least one is true:

- Two or more apps or services use the code.
- It must be released or versioned separately.
- It runs in a different environment or has conflicting dependencies.
- A boundary needs enforcement that folders cannot give.

Otherwise use a folder. A folder with a clean public surface is easy to promote later.

Each package needs a purpose you can state in one sentence, an explicit list of exports, its own declared dependencies, and no imports from the apps that use it.

## Growing a structure

Don't build folders for features that may come. Start simple and restructure when there is pressure:

- One feature's change keeps touching many folders → group by feature.
- A file has unrelated reasons to change → split it along those reasons.
- The same rule is edited in two places → extract it.

Move files and change behavior in separate steps. A reviewer can then trust that the move changed nothing.

## Warning signs

- You can't say in one sentence what a module does.
- A new developer would need to ask where something goes.
- Deleting a feature means edits across the whole project.
- Files named `helpers2`, `common`, `misc`, or `new-` something.
- A route or controller that holds business rules.
- Empty folders, or long chains of folders with one file each.
