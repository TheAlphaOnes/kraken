# SOLID in Practice

Contents: the five principles · working together · when not to apply · review checklist

The principles apply to modules, functions, and components as much as to classes. Where the text says "interface", a function signature or a type is often enough.

## Single Responsibility

**A module should have one reason to change.**

*Signs of trouble:* you need "and" to describe it. Unrelated features break when it changes. Its tests need a lot of unrelated setup.

*Do:* separate parts that change for different reasons. A signup flow can coordinate saving an account and sending a welcome message, while storage and messaging live in their own modules. Coordinating is a responsibility too.

*Don't:* give every function its own file. Code that always changes together is one responsibility.

## Open-Closed

**Add new behavior without rewriting stable code.**

*Signs of trouble:* each new case adds another branch to the same `if` or `switch`, often in several places.

*Do:* define what the cases have in common, and register each one.

```ts
type Exporter = (report: Report) => Promise<Blob>;

const exporters = { csv: toCsv, pdf: toPdf } satisfies Record<string, Exporter>;

export const exportReport = (format: keyof typeof exporters, report: Report) =>
  exporters[format](report);
```

A new format is one function and one entry. Removing one is just as local.

*Don't:* add an extension point for a second case that nobody has asked for. Two or three stable branches are fine as a `switch`. Existing code can still be edited when requirements change.

## Liskov Substitution

**Any implementation must keep the promises of the contract.**

*Signs of trouble:* a method throws "not supported". The caller checks which implementation it received. One version silently ignores its input.

*Do:* write contracts around behavior that every implementation truly has. Include what the types can't say: what happens on failure, whether order is kept, whether repeated calls are safe. Run one shared set of tests against every implementation.

*Don't:* use inheritance only to reuse code. Use composition.

For UI, a specialized component should still honor what its base promises, such as disabled, focus, and labels.

## Interface Segregation

**Depend only on what you use.**

*Signs of trouble:* implementations are full of empty methods. A change to one method forces edits in unrelated modules. A function takes a large object and reads two fields.

*Do:* split by capability, and combine where needed.

```ts
interface Readable { read(path: string): Promise<Uint8Array> }
interface Writable { write(path: string, data: Uint8Array): Promise<void> }

function loadTemplate(files: Readable, name: string) { /* can't write by accident */ }
```

*Don't:* split so far that callers always need five interfaces together.

## Dependency Inversion

**Business logic depends on a contract, not on a vendor.**

*Signs of trouble:* a rule can't be tested without a network or database. A vendor's types appear across the codebase. Changing a provider means editing business code.

*Do:* let the business side define the small contract it needs, implement it at the edge, and pass it in.

```ts
// Owned by the business logic, in its own words.
interface ExchangeRates { rate(from: string, to: string): Promise<number> }

export const makeConverter = (rates: ExchangeRates) =>
  async (amount: number, from: string, to: string) => amount * (await rates.rate(from, to));
```

The real service and a test stand-in both fit.

*Inversion and injection differ.* Inversion is the design: depend on a contract. Injection is the technique: receive the dependency instead of creating it. A function argument is enough, and a container is rarely needed.

*Don't:* wrap stable things such as the standard library, or add an interface for every class. A real boundary is something external, slow, unpredictable, or likely to be replaced.

## Working together

Clear responsibilities show where the boundaries are. Small contracts sit on those boundaries. Implementations honor the contracts, so they can be swapped. New cases then arrive as new code instead of edits to old code.

The aim is change that is predictable and local: easy to understand, extend, replace, and remove.

## When not to apply

Skip the abstraction when:

- There is one implementation and no concrete reason to expect another. Testing a slow or external dependency is a concrete reason.
- The code is short, stable, and clear as it is.
- You can't name the problem it solves.
- A reader would have to open more files to understand the same behavior.

Removing a wrong abstraction is a good refactor: inline it, look at what is truly shared, and extract again only if needed.

## Review checklist

- [ ] Each module's purpose fits in one sentence.
- [ ] Business logic, infrastructure, and presentation are separate.
- [ ] New cases don't require the same branch to be edited in several places.
- [ ] Implementations are interchangeable, with no "not supported" methods.
- [ ] Callers depend only on what they use.
- [ ] Business rules can be tested without real external services.
- [ ] Each abstraction solves a problem that exists now.
