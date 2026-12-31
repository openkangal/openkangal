# ADR-0010: Macros are scripts in a small language of our own

- **Status:** Accepted (2026-12-26).

## Context

Macros shall be readable, take questions, conditions and loops, run line by
line, stop when told to, and still run with later versions. The program also
runs in a browser, where nothing may block, and macros will lie in documents
for years.

## Decision

- **One form.** A recorded macro is the text of a script. There is no second
  form for "simple" macros. Its functions are the steps of the journal
  ([journal.md](../design/journal.md)) by the same names, so a macro goes the
  way of a click and of an agent.
- **The language is ours**: `kangal-script`, without a dependency. Its syntax is a
  part of that of Rhai, so what people know or read elsewhere holds; it has one
  kind of number.
- **The machine can rest anywhere.** It works in slices: a run pauses before a
  line, waits for an answer or for the next frame without a thread.
- **Limits are built in**: work, values held, depth, text length, calls. There
  is no function for files, the network, the clock or other programs.
- **A version in the first line** (`// openkangal macro 1`). What a version has
  keeps its meaning; commands and dialog rows are named by ids, which are never
  given another meaning (ADR-0007).

## What was looked at

As published on crates.io on 2026-12-26:

| Language | Licence | Why not |
|---|---|---|
| Rhai 1.27 | MIT or Apache-2.0 | needs `smartstring`, which is MPL-2.0: `deny.toml` refuses it |
| Rune 0.14 | MIT or Apache-2.0 | about twenty direct dependencies, parts for asynchronous code; the language still changes (0.x), stored macros would break |
| Koto 0.16 | MIT | the language still changes (0.x) |
| Starlark 0.14 | Apache-2.0 | over thirty direct dependencies, one for terminals; still 0.x |

## Consequences

- We maintain about 3 000 lines. They are separate from the program and have
  their own tests.
- If Rhai loses that dependency, its engine could take the place of ours: the
  syntax fits, but integer division and the pauses would need work.
- Compiled plugins are a decision of their own.
