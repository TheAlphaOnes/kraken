# Building a UI System

Contents: the goal · before building · layers · parents and children · component API · states and accessibility · consistency · fixing an inconsistent UI · warning signs

The examples use React and TypeScript. The ideas apply to Vue, Svelte, SwiftUI, Flutter, and others.

## The goal

One decision, one place. If the corner radius, the pressed effect, or the error style changes, one edit should update the whole app. When screens style themselves, every screen becomes a slightly different app.

## Before building

1. List the components and tokens that already exist.
2. Find how similar screens solve the same problem.
3. Choose: use what exists, add a variant, compose a new piece, or create a primitive. Prefer the earliest option that fits.

If the project uses a component library, build on it. Wrap its components only where you need to apply your tokens or narrow the options. Don't create a rival set.

## Layers

| Layer | Owns | Must not contain |
| --- | --- | --- |
| Tokens | Raw values, with semantic names | Components |
| Primitives | One basic element, its variants and states | Business meaning |
| Composites | A reusable arrangement of primitives | Data fetching, feature wording |
| Feature components | Mapping of one feature's data to composites | New visual styles |
| Screens | Layout, data loading, navigation | Raw colors, sizes, fonts |

**Name tokens by purpose**, not appearance: `textMuted`, not `gray500`. A theme change then keeps the names true. Keep the scales short. Six spacing steps get used consistently, and twenty become guesswork.

Don't build all the layers up front. Start with tokens and the few primitives the first screens need, then add as real screens ask.

## Parents and children

When several components share a shape or behavior, find what is the same and what differs.

- **The parent owns the same parts:** structure, spacing, states, focus handling, motion, accessibility.
- **The children supply the different parts:** content, icon, action, tone.

### Pattern 1: a base with specializations

For components that behave alike but differ in content.

```tsx
// Shared: layout, spacing, press behavior, accessibility.
function ListItem({ leading, title, detail, trailing, onPress }: ListItemProps) { /* ... */ }

// Feature: maps its own data to the shared shape. Adds no styling.
function TrackItem({ track, onPlay }: TrackItemProps) {
  return (
    <ListItem
      leading={<Artwork src={track.cover} />}
      title={track.name}
      detail={track.artist}
      trailing={<Duration seconds={track.length} />}
      onPress={() => onPlay(track.id)}
    />
  );
}
```

Improve `ListItem` once and every list in the app improves.

### Pattern 2: a parent with named parts

For a component whose sections vary by use. The parent shares state with its parts, and callers choose which parts to include.

```tsx
<Field error={errors.email}>
  <Field.Label>Email</Field.Label>
  <Field.Input value={email} onChange={setEmail} />
  <Field.Hint>We only use this for receipts.</Field.Hint>
  <Field.Error />
</Field>
```

`Field` connects the label, hint, and error to the input for assistive technology. No form has to remember to do it.

### Pattern 3: shared behavior without shared looks

When components behave alike but look different, share a hook or function (`useDisclosure`, `useSelection`) instead of forcing one component to serve both.

Prefer composition to class inheritance. Keep to one or two levels of wrapping, because deep chains are hard to follow.

## Component API

- **Variants over overrides.** `tone="danger"`, not a custom color passed in. Each escape hatch is a future inconsistency.
- **One prop for one choice.** `variant="quiet"` is better than `isQuiet`, `isPrimary`, and `isGhost`, which allow impossible combinations.
- **Slots over flags.** When you want `showIcon`, `iconPosition`, and `iconColor`, accept an element instead.
- **Same words everywhere.** If one component uses `size="sm"`, the others shouldn't use `small`.
- **Good defaults.** The most common use should need the fewest props.
- **Outer spacing belongs to the parent.** A component that sets its own margins can't be placed freely.
- **No business data in shared components.** Accept `title`, not `invoice`.

## States and accessibility

Build these into the shared component, so no screen can forget them:

- Default, hover, pressed, focused, selected, disabled, loading.
- For data: loading, empty, error with a way to retry, and partial.
- Long text, missing images, large font settings, small screens.
- Correct role and label, keyboard use, visible focus, enough contrast, a comfortable touch target.
- Reduced motion.

## Consistency

- The same action looks, reads, and behaves the same on every screen.
- The same meaning always uses the same color and icon.
- Spacing comes from the scale. Alignment follows shared layout components.
- One motion style: the same durations and easing for the same kind of change.
- One pattern each for confirming, notifying, and reporting an error.

## Fixing an inconsistent UI

When asked to clean up an existing UI:

1. Inventory the versions of each repeated element.
2. Agree on the version to keep. Where a difference looks deliberate, ask.
3. Extract tokens, then the most repeated component.
4. Replace usages in small steps, checking each screen visually.
5. Delete the old versions. The job isn't done while both exist.

## Warning signs

- A raw color, font size, or spacing value in a screen.
- Two components with nearly the same name or look.
- A style override repeated in several places. It is a missing variant.
- A shared component that checks which screen it is on.
- A component with so many props that callers copy a working example to use it.
- A wrapper that only passes its props through.
