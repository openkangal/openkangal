# ADR-0009: The commands are a crate above the core

- **Status:** Accepted (2026-12-24).

## Context

`kangal-core` had grown to 318 000 lines in one crate (200 000 without tests), and
most of its modules depended on each other in one cycle. A crate is what the
compiler builds as one piece, so an edit of one dialog compiled the document,
the session, the import and export and every other dialog again, with all their
tests.

The commands (the dialogs and drawing tools), the modules that register them
and the tool help were almost half of that code, and apart from a few places
nothing below them used them: the registry already finds a command by its id
([ADR-0007](0007-plugin-boundary.md)).

## Decision

- A new crate, **`kangal-commands`**, holds the commands, the modules
  (`modules/`), their texts and tool help, and the computations only commands
  need (running an analysis and its report, exploded views, mass, automatic
  constraints, drawing regions). It depends on `kangal-core`.
- **Nothing in `kangal-core` names a command's type.** The core starts a command
  by its id through the registry. Data a command shares with the session (a
  request, a setting, the key of a dialog row) is defined in the core.
- Five commands are opened on data and not by id: editing a feature, a sketch
  point or a constraint, the unit of an imported mesh, and the wait for a
  product. The core asks for them through `registry::Openers`, a table of five
  functions. It is not a place for general hooks: a new entry needs a command
  the session itself opens on data the registry's factory cannot take.
- A program calls **`kangal_commands::install()`** once when it starts (the
  application, the web page, the MCP server). Reading the registry without it
  panics with a message that says so: a program without commands and texts is
  never shown. A test program writes `kangal_commands::install_for_tests!();`
  once in its root file.
- Tests that need a command, a text or the ribbon are in `kangal-commands`, also
  those of a core module; tests that do not stay beside the code.

## Consequences

- An edit of a command compiles `kangal-commands` and the front ends, not the
  core. An edit of the core still compiles everything above it.
- Cargo refuses a dependency from the core to the commands, so the rule needs
  no check of its own.
- More of the core is `pub`: what only `kangal-commands` or its tests use is
  marked `#[doc(hidden)]` and is no promise to anyone else.
- Inside `kangal-commands` the core's modules are reached as `crate::doc`,
  `crate::session` and so on, because its root takes them in. A file can move
  between the two crates without a change of its imports.
- Test helpers several crates use are in `kangal-model/src/test_support/` and are
  compiled into the tests of each.
- `cfg(test)` of the core does not hold while the tests of `kangal-commands` run.
  The few switches and counters those tests need (`sketch::before_v52`,
  `dress_up::KERNEL_RUNS`, `constrain::BUILT`) are therefore always compiled:
  a thread-local value read where a sketch, a number or a cache entry is made.
- The document, the session and the import and export are still one crate; a
  later cut can take the formats out from under the session in the same way.

## Amendment, 2026-12-24: one crate per workbench

The commands grew to 61 000 lines and their tests to 86 000, so one changed line
compiled all of them. They are now one crate per workbench (`kangal-cmd-sketch`,
`-part`, `-surface`, `-assembly`, `-drafting`, `-analysis`, `-texture`,
`-general`) over a small common one (`kangal-cmd-base`), and none depends on another.
`kangal-commands` puts them together: it lists the modules, installs them and holds
the behaviour tests, one test program per area. The rule of this decision stays:
the core names no command's type, and nothing outside `kangal-commands` has to know
which crate a command is in.

Each workbench is a feature of the program, all on by default. They are linked in
when the program is built; loading them at run time was rejected, since Rust has
no stable binary interface, the web build cannot load them, and a document must
open the same way everywhere.
