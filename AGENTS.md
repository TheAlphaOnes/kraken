# Rules for every agent

Read `CLAUDE.md` completely before you change a file. It has the commands, the parts and the rules of this project.

## Instructions for subagents

A subagent knows only what you write. It does not know what the user said, what you decided or what you have in mind.

**Before you write**
- Read the code that the task changes. Name real files, functions and tokens, not guesses.
- Make each design decision yourself. If only the user can decide, ask the user first.
- Give one topic to each subagent. Split a task that has two topics.

**Each instruction has these parts, in this order**
1. **Goal**: what the user gets, and the exact words of the user.
2. **Now**: how it works today, with file paths and function names.
3. **Wanted**: each behavior as its own numbered item. State what the user does and what the app then shows.
4. **Look**: the position, size, spacing, color token, icon name, exact text, and the duration of each movement. Name an existing component that has the same look.
5. **States**: empty, loading, error, disabled, hover, focus, long text, narrow width, and animations off. State what each one shows. Write "does not apply" where that is true.
6. **Keys**: each key and its effect, and where the focus goes on open and on close.
7. **Edge cases**: each one with its expected result.
8. **Reference**: the file in the reference app to follow, or "none".
9. **Limits**: the files that the subagent can change, and what it must not touch or add.
10. **Checks**: each command to run, and each result that proves an item of "Wanted".
11. **Report**: the result of each numbered item, what was not checked, and each departure from the instruction.

Omit "Look", "States" and "Keys" only when the task changes nothing that the user sees. A research task has only a goal, exact questions, sources, limits and a report.

**How to write it**
- Always use the skill `asd-ste100` in strict mode. Use it for messages to a subagent that works, too.
- Write the instruction to a file, and run `python3 .agents/skills/asd-ste100/scripts/ste-lint.py <file>`. Correct each hard finding.
- Give numbers and names. Do not write "as fits", "if possible", "nice", "clean" or "for example" where you want one exact result.
- Tell the subagent to stop and ask when the instruction does not answer a question about behavior or look. It must not guess.

**Before you send it**
- Read it as a person who never saw this project. If two results are possible, add the missing detail.

**When the result comes back**
- Compare it with each numbered item. Send back each difference with its item number, what you see and what you want.
