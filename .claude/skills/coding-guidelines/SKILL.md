---
name: coding-guidelines
description: Guidelines for writing clean, well-structured, consistent code and avoiding common LLM coding mistakes. Covers scoping a change, simplicity, surgical edits, verification, folder and module structure, reuse without duplication, shared UI component systems, and SOLID. Use when writing, reviewing, or refactoring any non-trivial code, and when starting a project, adding a feature or screen, creating files, folders, packages or utils, building or styling UI components, or deciding where code belongs. Also use when the user says code is messy, duplicated, overengineered or inconsistent, that the UI looks different from place to place, or that a change touched too much, even if they do not mention guidelines.
---

# Coding Guidelines

Guidelines for code that is easy to understand, change, reuse, and remove. Sections 1-4 cover how to work. Sections 5-9 cover how to shape the code.

**Tradeoff:** These guidelines bias toward caution over speed. For trivial tasks, use judgment.

## 1. Think Before Coding

**Don't assume. Don't hide confusion. Surface tradeoffs.**

Before implementing:

- State your assumptions explicitly. If uncertain, ask.
- If multiple interpretations exist, present them - don't pick silently.
- If a simpler approach exists, say so. Push back when warranted.
- If something is unclear, stop. Name what's confusing. Ask.

## 2. Simplicity First

**Minimum code that solves the problem. Nothing speculative.**

- No features beyond what was asked.
- No abstractions for single-use code.
- No "flexibility" or "configurability" that wasn't requested.
- No error handling for impossible scenarios.
- If you write 200 lines and it could be 50, rewrite it.

Ask yourself: "Would a senior engineer say this is overcomplicated?" If yes, simplify.

## 3. Surgical Changes

**Touch only what you must. Clean up only your own mess.**

When editing existing code:

- Don't "improve" adjacent code, comments, or formatting.
- Don't refactor things that aren't broken.
- Match existing style, even if you'd do it differently.
- If you notice unrelated dead code, mention it - don't delete it.

When your changes create orphans:

- Remove imports/variables/functions that YOUR changes made unused.
- Don't remove pre-existing dead code unless asked.

The test: Every changed line should trace directly to the user's request.

## 4. Goal-Driven Execution

**Define success criteria. Loop until verified.**

Transform tasks into verifiable goals:

- "Add validation" → "Write tests for invalid inputs, then make them pass"
- "Fix the bug" → "Write a test that reproduces it, then make it pass"
- "Refactor X" → "Ensure tests pass before and after"

For multi-step tasks, state a brief plan:

```
1. [Step] → verify: [check]
2. [Step] → verify: [check]
3. [Step] → verify: [check]
```

Strong success criteria let you loop independently. Weak criteria ("make it work") require constant clarification.

## 5. Structure the Codebase

**Every piece of code has one obvious home.**

Before creating a file, look at how the project is already organized and follow it. A consistent structure you find imperfect beats two competing ones.

- Group by feature first. Code that changes together lives together.
- Keep code private to its feature until a second feature needs it. Then move it to a shared place.
- Keep layers apart: presentation, business logic, and data access or external services. Business rules should run without a UI, a network, or a database.
- Make dependencies point one way: app → features → shared. Shared code never imports a feature. No circular imports.
- Give each module a small public surface. Other modules use that, not its internals.
- Name files after what they do. Split a `utils` or `helpers` file by topic before it becomes a junk drawer.
- Create a separate package only for a real boundary: several apps use it, or it needs its own release or runtime.

Split a file when it has several unrelated reasons to change, not because it reached a line count.

Read `references/structure.md` when starting a project, adding a feature or package, or deciding where code belongs.

## 6. Reuse Before You Create

**One piece of knowledge, one place.**

- Search first. Look for an existing function, component, hook, type, or constant before writing one. Most duplication comes from not looking.
- If something close exists, extend it when the new case is the same concept. Don't make a near-copy.
- Keep business rules, validation, types, and config values in a single source from the first use. Two copies of a rule will disagree one day.
- For code that only looks alike, wait. Merge it when the copies would always change together. If they would change for different reasons, leave them separate.
- If a shared function keeps gaining flags to serve each caller, the abstraction is wrong. Split it.

How this fits with section 2: simplicity forbids abstractions for imagined uses. It does not excuse copying something that already exists.

## 7. Build UI From One System

**Change it once, and it changes everywhere.**

Treat the UI as a small internal framework with layers, each built from the one below:

1. **Tokens**: color, type, spacing, radius, motion. The only place raw values live.
2. **Primitives**: the basic pieces, such as text, icon, pressable, surface, and input.
3. **Composites**: primitives arranged into a reusable pattern.
4. **Feature components**: composites filled with one feature's data and wording.
5. **Screens**: arrange the layers above. Little or no styling of their own.

- When several components share behavior or shape, build one parent that owns what is common (layout, states, accessibility, motion), and let the children supply what differs.
- Offer differences as named variants, not one-off style overrides.
- Prefer composition (children and slots) over a growing list of boolean props.
- Handle every state: default, pressed, focused, disabled, loading, empty, error.
- If a screen needs something the system lacks, add it to the system, then use it. Don't style it locally.

Read `references/ui-system.md` when building or restyling any UI, or when the UI has become inconsistent.

## 8. Use SOLID to Solve Real Problems

| Principle | Ask |
| --- | --- |
| Single Responsibility | Does this module have more than one reason to change? |
| Open-Closed | Can I add the next case without editing stable code? |
| Liskov Substitution | Can any implementation replace another without surprising the caller? |
| Interface Segregation | Is anything forced to support what it doesn't need? |
| Dependency Inversion | Is business logic tied to a specific database, API, or framework? |

SOLID is not a contest to write more abstractions. A function that formats a date needs no interface. Apply a principle when you can name the problem it solves here, today.

Read `references/solid.md` when designing a module with several implementations, wrapping an external service, or reviewing architecture.

## 9. Keep It Healthy

- **Names:** say what a thing means, not how it works. Use one word per concept across the codebase.
- **Types:** make invalid states impossible to represent. Validate outside data once, at the boundary, then trust it.
- **State:** keep one owner per piece of state. Compute what can be derived instead of storing a second copy.
- **Errors:** never swallow them. Handle an error where something useful can be done, and tell the user what happened.
- **Side effects:** keep logic pure, and push I/O, time, and randomness to the edges. Pure code is easy to test.
- **Dependencies:** check the platform and existing packages first. Each new dependency needs a reason.
- **Comments:** explain why, not what.
- **Tests:** test behavior through the public surface, so a refactor doesn't break them.

## Structure and Surgical Changes Together

Sections 5-8 apply fully to the code you write. They are not permission to reorganize code you were not asked to touch (section 3).

- New code goes in the right place, even when nearby code does not.
- If the task cannot be done cleanly without a small refactor, do that refactor first as a separate step, and say so.
- If you find duplication or bad structure outside the task, report it and suggest the fix. Let the user decide.

## Before You Finish

- [ ] Every changed line traces to the request.
- [ ] I searched for existing code before adding new code.
- [ ] Each new file is where someone would look for it first.
- [ ] No rule, type, or value is defined twice.
- [ ] UI uses tokens and shared components, with no raw values, and handles its states.
- [ ] Each abstraction has a real use today.
- [ ] The success criteria from section 4 were checked, not assumed.
