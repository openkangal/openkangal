# Macros

Recording, changing and running macros. For users: [guide/macros.md](../guide/macros.md).
Why the language is our own: [ADR-0010](../adr/0010-scripts.md).

## Where things are

| Crate | Holds |
|---|---|
| `kangal-script` | the language: lexer, parser, compiler, the machine with its limits. Knows nothing of the program; what it can reach is its `Host` |
| `kangal-macro` | the functions of a macro (`host.rs`, `steps.rs`, `model.rs`), writing recorded steps (`write.rs`), questions, the run (`run.rs`), the command Macros... |
| `kangal-core` | recording and the ten macro commands (`interface/macros.rs`), one step on the workspace (`Workspace::step`), the undo group (`session_group.rs`) |
| `kangal-app` | the window (`macro_window.rs`) |

The core does not know the language: `kangal-macro` registers three functions
(`registry::MacroHooks`: write, check, run).

## Recording

`write.rs` turns each step of the journal into a call of the same name. Two
rules make the text fit another document:

- A feature that was there before is named by its name in the tree:
  `feature("xy plane")`; the second of the same name `feature("Pad.1", 2)`.
- A feature the recording made is `made("Sketch", 1)`: the first sketch the run
  makes. If one of them was deleted again, counting by kind would miss it, and
  the text says `made(3)`, the third feature.

Faces, edges and vertices keep their lasting names ([naming.md](naming.md)),
the ends of an edge included. Choices are written by the key of the option, not
by its place in the list. An angle is written in degrees if that reads back as
the same angle, else as `rad(...)`: a run is exact.

## A run

`Run::new` compiles and finds the questions that stand in the text; nothing is
done yet. `Run::advance` does one slice. Every step goes through
`Workspace::step`, the replay of one journal step, so it is refused for the same
reasons as a user's.

The run is one undo step: `Session::group_start` and `group_end` are steps of the
journal themselves, so that a recovery comes to the same history. A run that is
refused, stopped or fails closes its dialog and its group; what it did stays, and
one Undo takes it back. When another document becomes active, the run stops.

A macro command that asks for nothing runs at once, also for agents. One that
asks leaves the request `Interface::take_macro_call` to the front end. Agents use
`run_macro` with the answers; it never waits, a value without an answer is an
error that names it.

The first line of a recording, `settings(...)`, holds the settings that decide
what a step does ([journal.md](journal.md)). The run has them; at its end the
user has their own back, unless a step switched one.

## What a macro reaches

Commands are closed to macros and plugins until somebody opens them:
`Cmd::in_macros`, or the lists of `allowed.rs`. So a new command is refused, and
`macro_reach_tests` (in `kangal-commands`) fails until it stands in a list, or among
the closed ones with the reason: files, other documents, the user's own settings,
windows and materials, what only a person looks at. The check is made at each step
(`run`, `switch_mode`) and again at the command that is active after it, since a
double click or a command can start another one.

An open command may still have a button for a file. `Session::replay` therefore
empties every outlet of a document after each step (`outlets.rs`: file requests,
orders to the file manager and the vault, the export of a product, a plugin's
script), `Workspace::step` those of all documents. The one file that gets out is
that of `save_file`, set after the run by the program itself, only when the
permission is there; the user chooses its place. Pages and pictures that can hold
scripts (html, svg) are not among its kinds.

Reading files has no permission: it is closed. A plugin gets a file only by a row
of its dialog in which the user picks it.

The name of a call decides its step; the map at the end of a call cannot.

A script may give a function of its own the name of one of the program: its own goes first.
So a macro written before the program had a function of that name does what it always did.
Names of the language itself (`round`, `len`) stay closed.

## In a document

A part can keep macros (`DocState::macros`): Keep in the Part in the
macro window, a step of the journal of its own. They are texts there; nothing runs
them by opening the part, and they are no commands. Before one runs for the first
time the window shows its text and what it can do, and waits for the user. The
answer holds for this very text until the program ends; it is not stored, so a
part cannot bring it along. The session holds it (`interface/macro_trust.rs`). Copy to
My Macros asks the same, since the user's own macros run without a question.

Agents read and change the texts with the tool `macros`, keep one in the part and
take it out, each an undo step. One kept in a part runs for them (`run_macro` with
`kept`) once the person at the window has agreed to that text there; until then the
answer is the text and what the person has to do. A text an agent keeps counts as
unread: only a person agrees.

## Limits

50 million steps of work, 3 million values (the keys of maps and long texts count),
200 calls within each other, 10 000 printed lines of together 4 MB, 1 MB of script.
Copies of lists, sorting and printing are paid for by their size. A text of any shape is refused or run, never a crash: the parser
bounds how deep expressions lie in each other.

## Not built

- Macros in products, drawings and analyses, and in a folder of the user. Plugins are in
  [plugins.md](plugins.md).
- In a product, what a macro changes in other documents stays a step of its own
  there.
- Full numbers in the lists of dialogs: `row` gives the value of a row, but the cells `rows`
  gives are the texts the command has made, with the decimals of the options.
- Editing a cell of a table is recorded by the cell's key; a table whose rows
  moved gets the value elsewhere.
