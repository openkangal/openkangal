# Agent brief

The short version of the project rules for a delegated work package. Read this
file, the [layer pattern](patterns/README.md) of every crate your package
touches, and the files your task names. Open
[DEVELOPING.md](DEVELOPING.md) or a design note only when you meet a question
these files do not answer. What belongs on which branch, how a wish or a fault is judged
and what has to go with a change stands in the [rules](rules/README.md).

New code takes the shape its layer's pattern gives. If your package needs a
shape the pattern lacks, follow the closest example in code and propose the
pattern change in your report.

## What the program is

OpenKangal: a CAD program in Rust. The usual behaviour of large CAD programs, a window with **one ribbon**. Own B-rep kernel, own constraint solver, egui
GUI on desktop and web (wasm), an MCP server for AI agents.

| Crate | Holds | May depend on |
|---|---|---|
| `kangal-solve` | constraint solver | nothing |
| `kangal-geom` | curves, surfaces, B-rep, intersection, booleans, measuring, tessellation | nothing |
| `kangal-kernel` | the operations: revolve, fillet, shell, sheets, surfaces, ... | geom |
| `kangal-core` | document, features, `Session`, the registry, import and export | kernel, solve |
| `kangal-cmd-<workbench>` | commands of one workbench, the modules that register them (ribbon places, texts), tool help | cmd-base, core; never another workbench |
| `kangal-commands` | the workbenches together; the behaviour tests | cmd-* |
| `kangal-mcp` | MCP server | core, commands |
| `kangal-app` | egui window, renderer | core, commands, mcp |

- Behaviour lives in `kangal-core` and the crates of commands: the GUI and MCP only report events to
  `Session` and draw what it returns. No command-specific code in `app.rs`; if
  the shared mechanism lacks something, extend the mechanism (`FieldValue`,
  a request, a `Command` hook).
- Geometry lives in `kangal-geom` and `kangal-kernel`, exact (no values derived from the display
  mesh). Every solid a kernel operation returns passes `check_solid`; a case
  that cannot be done is a clear error, never a broken solid and never a
  weakened checker.
- **Nothing in `kangal-core` names a command's type** ([ADR-0009](adr/0009-commands-above-the-core.md)):
  the core starts a command by id through the registry; data both need is defined
  in the core.
- No platform APIs in kernel, core and commands; everything builds for wasm.

## Rules

- **English only** in UI text, code, comments, docs, commits. Keep the i18n
  tables, add no other language.
- **No new dependencies** unless permissive (MIT / Apache / BSD / Zlib) and
  really needed; none for core functions. Clean room: no assets of other programs,
  icons are original drawings.
- **Dialogs:** a command with inputs opens its dialog at once with selection
  boxes; an empty selection is never an error.
- **Do not edit** `ROADMAP.md`, `BACKLOG.md`, `DEVELOPING.md`, `ARCHITECTURE.md`,
  `README.md`: propose text for them in your report. Design
  notes under `docs/design/` are yours to add.
- **Git:** work on your worktree branch, small commits by subject,
  no co-author lines. Never push, never touch the remote or CI.
- A decision (a default, an exception, something left alone on purpose) stands
  as a short comment right above the code it concerns, with its reason.
- **File layout** (the code must stay maintainable):
  - One file, one responsibility, named after it. A new file starts with a `//!`
    comment that says what it holds and links its design note.
  - Aim for under 600 lines; past 1,000 split it into a folder with `mod.rs` (types and
    entry points) and one file per part. Tests go in their own `*_tests.rs` file.
  - Do not add features to files over 1,500 lines (the list
    is `xtask/src/file_size_tests.rs`, whose test fails when one grows). Put the new code in its own file and leave only the
    declaration and the call there.
  - A feature's kernel code, core data and build, command, dialog and tests sit in the
    folders of their layer under the same name, so one search finds them all.
  - No copied helpers: a second user moves the helper to a shared module. No dead code,
    no commented-out code, no `misc` or `utils2` files.
  - A new file is listed in the layer table of DEVELOPING.md.
- **Shared tables** are per module (`kangal-cmd-<workbench>/src/modules/<area>.rs`,
  `help/<area>.rs`, `kangal-app/src/icons/<area>.rs`; `command/` stays shared):
  add in one block, at the end of the table or section where the order allows;
  other agents may work in the same area.
- Trials and tests use realistic parts (bracket, flange with a hole
  pattern, shaft with grooves, housing), not single blocks, and where the GUI
  is involved they are built step by step through the GUI harness (press,
  click, type, keys) the way a user would.
- Read [rules/hardware.md](rules/hardware.md) before you write anything that computes for more than a second.
- Read [rules/tests.md](rules/tests.md) before you write a test or judge a failed one.
- Every bug you find gets a regression test. A test must fail for the right
  reason (check geometry or state, not only "no panic").
- **Fix the class, not the case.** ([Lessons](rules/lessons.md)) Before fixing a finding, find its root
  cause and ask which other inputs, tools and situations share it (other
  surface types, tangent or coplanar cases, edits and rebuilds, other
  commands using the same code path, MCP and GUI alike). Fix it where all of
  them pass, and test the siblings too, not only the reported part. When you
  add a tool, design it for the situations users will meet next (edits of
  its inputs, degenerate and tangent inputs, references that move), not only
  the example in the task. Name in your report the related cases you covered
  and the ones still open.

## Checks (all must pass before you report; warnings are errors)

```bash
cargo xtask fmt --check
RUSTFLAGS="-D warnings" cargo clippy --workspace --all-targets --all-features
RUSTFLAGS="-D warnings" cargo test --workspace
RUSTFLAGS="-D warnings" cargo test -p kangal-app --features snapshots
RUSTFLAGS="-D warnings" cargo build --workspace --target wasm32-unknown-unknown
```

Tests over about 20 s are ignored unless the `slow-tests` feature is on
(`--features kangal-kernel/slow-tests,kangal-commands/slow-tests`). If you change the
fillet or boolean code, run the slow ones you touched by name with that feature.

Run them in the foreground with a long timeout. Keep test runs light: while
developing, run only your new tests and the tests of the crate you changed
(`cargo test -p kangal-commands --test <area> <filter>`, `-p kangal-core <filter>`), never the whole workspace; run the full list
exactly once, at the end, and again only if something failed. Run the snapshot
line only if you changed `kangal-app` drawing, dialogs or panels.
The kernel suite takes about a minute.

## Adding a command (checklist)

Details for each step are in the layer patterns
([kernel](patterns/kernel.md), [core](patterns/core.md),
[mcp](patterns/mcp.md), [app](patterns/app.md)). A new Part Design feature
tool starts with `cargo xtask new-tool` ([core](patterns/core.md),
Scaffolding a feature tool): it writes steps 2 to 7 and the counts as a
compiling skeleton, so the work is the geometry, the dialog's checks and the
tests.

1. Kernel operation with tests, if one is needed.
2. Feature kind in `kangal-model/src/doc/`: the data in the file of its family,
   the variant and `tag` in `feature_kind.rs`, `depends_on` and the dress-up
   hooks in `kind_rules.rs`, `deletable` in `delete.rs`; its `params/fields.rs` rows, tree and summary tables,
   built in `build/apply.rs` / `dress_up.rs` / `pattern.rs` with face names. A stored
   change is a file format change: describe it in `format/types/`, run
   `cargo xtask format-bump` (files of the version before are refused from then on; until the first public
   release additions belong to version 1 and need no bump) and add a part
   that uses it to `kangal-core/tests/samples/`, with its expected summary.
3. The command, in `kangal-cmd-<workbench>/src/commands/`: a `DressUp` struct for edge/face modifiers, otherwise a
   `Command` built on `commands/feature.rs` (`Outcome`, `note_row`,
   `feature::commit`); its line in the crate's `edit_feature.rs` opens it on a
   double-click. Dialog rows are `FieldValue`s; see the enum in
   `kangal-model/src/command/field.rs` for the full list.
4. Register it in its area's module, `kangal-cmd-<workbench>/src/modules/<area>.rs`
   (docs/design/registry.md): `r.command(Cmd::new(id).on(..).create(..))`, its
   ribbon place (`r.item`, or a new `r.group`), a variant of an existing tool
   joins its family (`r.family`), a toggle is a `r.palette_item`. A group shows
   at most four large items (`Group::large`, `MAX_LARGE`) and six small ones
   beside them (`Group::small`, `MAX_SMALL`); name a new tool in `small` when
   it should be one click away. A new area is a new
   module file and one line in `modules::BUILTIN`.
5. Text keys in the module's `TEXT` table (`<id>`, `<id>_title`, prompts,
   labels, errors), in English; the third column stays empty.
6. Icon in `kangal-app/src/icons/<area>.rs` (a drawing and its `r.icon` line).
   A command whose ribbon group or id says nothing of its aim, and every study kind, is named in
   `kangal-mcp/src/map/aims.json` ([ability-map](design/ability-map.md)).
7. Tool library entry (`ToolHelp`) in `kangal-cmd-<workbench>/src/help/<area>.rs`, then
   `UPDATE_TOOLS_MD=1 cargo test -p kangal-commands tools_md`. Tests say what is
   missing.
8. Tests: behaviour in `kangal-commands/tests/<workbench>/session_<area>_tests.rs` (both flows, errors, undo /
   redo, save / open); a GUI click test in `kangal-app` (`app_<area>_tests.rs`) if the GUI gained a
   behaviour; a snapshot (`app_snapshots/`, `snap(&mut h, name)`) if it gained
   a look. Look at every snapshot image you add or change.
9. Macros: a line in `kangal-macro/src/allowed.rs`, or the reason why it is closed to them. MCP: a new
   command needs no tool (`run_command` takes any id); a new
   `FieldValue` or event needs handling in `kangal-mcp/src/{state/, tools/}`.

## Report (once, then stop)

Branch and commits; what works; what you verified and how (test counts); which
snapshots are new or changed and which you looked at; what is open or refused;
existing files you changed outside your package and why; proposed text for the
shared docs. Do not repeat the report.
