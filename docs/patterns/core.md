# Pattern: core (`kangal-core`, `kangal-cmd-*`, `kangal-commands`)

All behaviour lives in these crates. `kangal-core` holds the document,
features, rebuild and `Session`; above it one crate per workbench,
`kangal-cmd-<workbench>`, holds its commands, the modules that register them, their
texts and help; `kangal-commands` puts the workbenches together and tests them
([ADR-0009](../adr/0009-commands-above-the-core.md)). **Nothing in `kangal-core`
names a command's type.** The GUI and MCP only report events to `Session` and
show what it returns.

Paths on this page: `commands/`, `modules/`, `help/` and `edit_feature.rs` are in
`crates/kangal-cmd-<workbench>/src/`, `core_tests/` in `crates/kangal-commands/src/`,
the behaviour tests in `crates/kangal-commands/tests/<area>/`; `doc/`, `build/`, `params/`,
`links/`, `format/`, `command/`, `tree_ops.rs`, `extrude/`, `dress_up.rs` and `pattern.rs` in `crates/kangal-model/src/`,
`naming.rs` in `crates/kangal-sketch/src/`, the session and the registry in `crates/kangal-core/src/`. **A workbench's crate never depends on another's**: what
a second one needs moves to `kangal-cmd-base`. Code of the commands writes `crate::doc`,
`crate::session` as the core does.

## Feature kind

A stored feature is a variant of the closed enum `FeatureKind`
(`doc/feature_kind.rs`). A new kind touches, in one block each:

- `doc/`: its data in the file of its family; `tag()` in `feature_kind.rs`,
  in `kind_rules.rs` `depends_on()` (`users_of` is derived from it),
  `is_dress_up()` / `dress_up_objects()` if it modifies faces or edges,
  in `delete.rs` `deletable` if not a plain solid feature.
- `params/fields.rs`: its parameter rows (name, kind, dialog key, field), so
  parameters and formulas can drive it.
- `tree_ops.rs` name table; `links/`: `Links` for the data in the file of its
  area (every place that names another feature) and its line in
  `FeatureKind::visit_links`; kind list in `kangal-commands/tests/common/summary.rs`.
- `registry.rs` hooks via its module: `r.feature(FeatureHooks { kind, command,
  tree_icon })` (a test checks every kind has hooks and the reverse).
- File format: describe the kind in `format/types/`, run `cargo xtask
  format-bump` (it sets the version everywhere; a program reads its own version
  and no other), add `kangal-core/tests/samples/<name>.kpart` and
  `<name>.expected.json`. Until the first public release additions belong to format
  version 1 and need no bump ([kpart, 6](../format/kpart.md#6-versioning)).

## Scaffolding a feature tool

Start a new Part Design feature tool with the generator; it writes every
step of this page and of [app.md](app.md) / [mcp.md](mcp.md) that is the same
for every tool, and the result compiles and passes its tests:

```bash
cargo xtask new-tool draft_angle --name "Draft Angle" --title "Draft Definition" \
    --angle angle=5 --faces faces --element neutral
```

Inputs: `--length <field>=<mm>` and `--angle <field>=<degrees>` (parameters),
`--faces <field>` (`Vec<FaceName>`), `--edges <field>` (`Vec<Meet>`),
`--element <field>` (`Option<Reference>`: a plane, face, edge or sketch element),
each repeatable; `--module` (default `part_design`), `--group` (default
`tb_dress_up`), `--kind`, `--file`. `--dry-run` lists the files; `cargo xtask
help` has the rest.

It generates: the data struct, `FeatureKind` variant, tag, `depends_on`,
`is_tool_feature`, tree names and reference remapping, the build stub
`<file>.rs` (returns `err_<id>_not_built`), the dialog `commands/<file>.rs`
with its selection boxes and value rows, its line in
`edit_feature.rs`, the parameter rows, `Cmd` / ribbon item / `FeatureHooks`, the `TEXT` rows, the `ToolHelp`
entry and `docs/TOOLS.md`, a placeholder icon, the viewport and MCP lists, a
session test, both count tests, and the file format bump (`FORMAT_VERSION`,
`format/` description and all-features entry, the version of the samples,
change-log row, regenerated specification and schema).
The bump alone is `cargo xtask format-bump --title .. --change ..`.

What it leaves (it prints the list; `grep -rn "TODO(<id>)" crates docs`): the
geometry, the dialog's value checks and pick filters, the third column of the texts (rows carry
`TODO-TR`: empty it, the window is English only for now), the icon drawing, the help text, the real tests, the sample
file holding the new feature, the design note. Generated code goes above
`// new-tool: <place>` marker lines in the shared files; keep them (a test in
`xtask` checks they are all there, `cargo xtask check`).

## Build

`build/apply.rs::apply` matches the kind and calls one function per kind:

```rust
fn apply(doc: &Document, data: &Kind, feature: FeatureId, input: Option<&Body>)
    -> Result<Body, Failure>
```

- Dress-ups go to `dress_up.rs`, patterns to `pattern.rs`, extrusions through
  `extrude::tool`.
- Faces: input faces keep their names; new faces get `FaceName { feature,
  role, element, piece, instance }` with roles from `naming.rs`; copies use
  `FaceName::copied`. `number_pieces` separates split faces.
- Kernel errors become `Failure { key: "err_<op>_...", detail }` in one
  mapping function per operation (`dress_up::failure` is the model), with face
  words from `Detail`; unexpected variants map to `err_bool_input` /
  `err_bool_result`.
- Do not rerun the kernel when inputs did not change (tests count runs with
  `dress_up::KERNEL_RUNS`).

## Command

Pick the smallest mechanism that fits:

1. **Dress-up style** (selects edges or faces of the body, has values): a
   struct implementing `DressUp` plugged into `DressUpCommand<T>`
   (`commands/dress_up_command.rs`); `commands/chamfer.rs` is the model.
2. **Feature with its own dialog**: implement `Command` (`command/mod.rs`), using
   `commands/feature.rs`: `Outcome::{Missing, Failed, Made}` for the state,
   `note_row` for the status row, `feature::commit` to finish. `pad.rs` is the
   model; `pattern.rs` for several kinds in one dialog.
3. **Variants of one tool** are one command type with a kind parameter and a
   family in the ribbon, not separate commands.

Dialog rules:

- The dialog opens at once with empty selection boxes; an empty selection is
  never an error. "Missing input" is said only on OK (`ready()?`).
- Rows are `Field { key: "f_...", value: FieldValue::... }`. Check the
  `FieldValue` enum for the row kinds; a new variant also needs MCP handling
  (see [mcp.md](mcp.md)).
- `feature::commit` makes the undo checkpoint and selects the result: one
  command, one undo step. Commands never push undo otherwise.
- Solid features return `needs_body() -> true`.
- Errors from commands are `&'static str` text keys.

## Registration and text

In `modules/<area>.rs`:

```rust
r.command(Cmd::new("edge_chamfer").on(PD).create(|_| Box::new(ChamferCommand::default())).order(n));
r.item("tb_dress_up", 20, "edge_chamfer");     // ribbon place; r.family for variants
r.feature(FeatureHooks { kind: "Chamfer", command: Some("edge_chamfer"), tree_icon: "edge_chamfer" });
```

- Text rows `(key, English, "")` in the module's `TEXT`. The third column is
  for a translation and stays empty: the window is English only for now.
- Help entry (`ToolHelp`) in `help/<area>.rs`, then
  `UPDATE_TOOLS_MD=1 cargo test -p kangal-commands tools_md`.
- A group shows at most four large items and six small ones (`Group::large`,
  `Group::small`; ADR-0006). A new area is a new module file and
  one entry in `BUILTIN` of `kangal-commands/src/modules/mod.rs`.

## Tests

Session tests in `tests/<workbench>/session_<area>_tests.rs`, listed in
its `main.rs`. A test of the core that needs no command, text or
ribbon stays beside its code in `kangal-core`; there the registry is empty and
reading it panics. Flow: `Session::new()`, `s.run(id)`,
`s.set_field(key, value)`, picks, `s.ok()`; assert `s.error`, document state,
`s.cx.build.shapes`, exact volumes, face names, `assert_valid(&s)`. Every
feature has one round-trip test: undo, redo, save (`document_text`), open
(`Session::new().opened(..)`), redefine (`activate`).

## Do not

- Put command-specific code in the GUI or MCP; extend the shared mechanism
  (`FieldValue`, a request, a `Command` hook) instead.
- Use `std::fs`, `SystemTime` or threads outside `#[cfg(not(target_arch =
  "wasm32"))]` or tests.
