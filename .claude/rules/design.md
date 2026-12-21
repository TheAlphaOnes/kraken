---
paths:
  - "src/**/*.{vue,css}"
  - "index.html"
---

# Design rules

Base system: `maya-design`. Read its `references/` file for exact values before you build.

## Decisions where sources disagree

These override the skills:

- **Smooth, not snappy, and no bounce.** Movement uses `glide()` from `src/ui/motion.ts` (Motion for Vue, springs with `bounce: 0`). Small controls use `fast` and `quick` (0.16 to 0.22s), panels use `quick` to `slow` (0.22 to 0.36s). The user found 0.45 to 0.6s too slow. This replaces the 300ms limit and the expo ease-out curve in the skills, which the user found too snappy. Add no second animation library.
- **Movement must be visible.** A sliding highlight travels through the space between its two places. Stagger under 50ms per item.
- **Icons: `reicon-vue` only**, except file types (`src/ui/file-icons/`). This is the reicon.dev package. No Lucide, Phosphor or hand-drawn icons.
- **Custom controls.** Build our own controls on semantic HTML. Do not ship default browser or OS styling.
- **Sound is off** unless the user asks for it.
- **Heavier numerals.** Do not use thin weights for large numbers. Use `tabular-nums` for data.
- **Minimal.** The user removes headers, boxes and padding that do no work. Rows in a sidebar are one 28px line. Icons go without labels where the tooltip is enough. Scrollbars are thin and show only under the pointer.
- **Muted text fails AA contrast.** Use `--text-muted` only for disabled or decorative text. Text that people must read uses `--text-secondary` or stronger.
- **No white body text on Maya's light-mode intent base colors.** None reach 4.5:1 (success 3.6, warning 2.3, danger 4.49, info 4.2). Use a darker shade for filled buttons, and check the pair.

## System

- Raw colors, sizes, radii, shadows and durations live only in the token file in `src/styles/`. Components use semantic tokens.
- Layers: tokens → primitives → composites → feature components → screens. Screens add no styling of their own beyond layout.
- If the system lacks something, add it to the system. Offer named variants, not style overrides.
- Components own their padding. Parents own the gaps. No outer margins on components.
- Nested radius = outer radius minus padding. At most 3 stacked surfaces.
- Shadows have two layers. Borders are semi-transparent.
- The app is dark only. The default theme is in the Kraken brand colors, which replace the Maya palette. Lavender is for accents, and quieter text is close to grey. A new color token also goes in `src/features/themes/theme-file.ts` and `docs/themes.md`. Add a light theme only when the user asks.

## Interaction

- Press: `scale(0.96)`. Hover and press use `--duration-fast` and `--ease-out`.
- Animate only `transform` and `opacity`. Exception: a panel that opens or closes may animate between two resolved widths.
- For larger transitions, let the parts finish at slightly different times. Never `transition: all`. Linear easing only for progress.
- No animation on keyboard navigation, typing or other high-frequency actions.
- Every animation needs a one-sentence reason and a `prefers-reduced-motion` fallback.
- Hit targets are at least 40×40px. Expand small controls with a pseudo-element. Exception: dense sidebar rows and their buttons are 28px.
- Overlays use `<Teleport to="body">`, trap focus, return focus on close, and close on Escape. Destructive dialogs need an explicit choice.
- Everything works by keyboard, with a visible focus ring. Icon-only buttons have an `aria-label`.

## Completeness

Every screen ships with these, without being asked:

- Default, hover, pressed, focused, disabled, loading, empty and error states.
- Search on every list and picker.
- A way to undo or remove anything the user can create or connect. Confirm if it is destructive. If it is blocked, say why.
- Only truly necessary fields are required.
- Empty states offer the next action.
- The primary action stays in a fixed place in sheets and dialogs.

## Taste

- A sketch or mockup is a layout direction. Do not copy it literally; apply hierarchy, spacing and type on top.
- Calm and professional. Strong hierarchy through color, contrast and weight.
- Avoid AI defaults: purple gradients, glow, glass on everything, identical card rows, eyebrow labels, decorative status dots.
- Use explicit words over unlabeled bars or gauges.

## Copy

- Sentence case, active voice, plain verbs. No em dashes in UI text.
- Buttons say what happens: "Save changes", not "Submit". Keep the same verb through the flow.
- Errors say what went wrong and how to fix it.
