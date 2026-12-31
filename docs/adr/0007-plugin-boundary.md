# ADR-0007: Tools register themselves; the plugin boundary

- **Status:** Accepted (2026-11-18). How plugins are written: [ADR-0011](0011-plugins.md).

## Context

Before this decision a tool was spread over a few central constant tables: the command list
and the ribbon groups and menus in `workbench.rs`, the large buttons in
`ribbon.rs`, about 1 270 strings in `i18n.rs`, the factory match in
`commands/mod.rs`, the list of help tables in `help.rs`, the icon list and one
large `match` in `kangal-app/src/icons.rs`, and the tree icon of each feature kind
in `tree_icons.rs`. Adding a tool meant editing six to eight files that every
package also edited, which is where most merge conflicts came from, and a
plugin had no way in at all. The plugins need
a ground to stand on.

## Decision

1. **Modules register what they own.** A module is a plain unit of compiled-in
   code with one `register(&mut Registrar)` function
   (`kangal-cmd-<workbench>/src/modules/<name>.rs` since [ADR-0009](0009-commands-above-the-core.md)). It registers its commands (id, the
   factory of an interactive command, the workbench it needs, the default
   shortcut, "tool option" and "works without a document"), where they sit
   (ribbon groups with their large items, families, palette toggles, menus, the
   tree's contextual menu, mode families, old aliases), its strings (English and
   Turkish), its help entries, and the hooks of the feature kinds it makes (the
   command that makes and edits the kind, its tree icon). The built-in modules
   are listed once, in `kangal_commands::modules::BUILTIN`.
2. **One immutable registry, built once.** `kangal_core::registry::registry()`
   builds it the first time it is read (start-up) and never changes it; the
   accessors front ends used before (`workbench::commands()`, `workbench()`,
   `quick_access()`, `i18n::tr`, `help::entry`, `ribbon::defaults()`) read it.
   Order is explicit (an order key per command, group, item and menu entry;
   ties in registration order), so it never depends on module order or a hash.
   The built-in modules carry the order keys of the old tables: menus, ribbon,
   the tool library, TOOLS.md, MCP lists and journals are unchanged.
3. **Checks at registration.** Duplicate command ids, strings, help entries,
   groups or feature kinds; an item, menu entry, alias, finish command or
   feature hook naming no command; a command, group or family without a name
   string; a command without a help entry; a family whose members are not side
   by side in its group; large items a group does not have; default shortcuts
   that clash between commands available together. A debug build panics at
   start-up with the list; tests assert it is empty. A string without English
   is a problem; a string without Turkish is allowed while the UI is English
   only, but a test keeps their number from growing.
4. **Icons stay in the front end.** The core knows icon *ids* only (a feature
   kind's tree icon is an id). `kangal-app/src/icons/<module>.rs` registers the
   drawings of each core module's commands into the app's own icon set, checked
   the same way (an icon of no command, a toolbar command without an icon), so
   `kangal-core`, `kangal-mcp` and headless use stay free of egui.
5. **No link-time magic.** Registration is explicit calls from one visible list:
   no `inventory` / `linkme` / constructor sections, which are fragile on wasm and
   hide what is registered. No new dependency.

## What a plugin may register

- Commands with an interactive factory (`Cmd::create`): its state machine is a
  `Command` that reads and changes the document only through `Cx` and returns
  results the `Session` applies, as every built-in one does. Immediate commands
  that the session handles itself (Undo, the views, toggles, workbench changes)
  stay core.
- Ribbon groups in an existing workbench, items in any group, families, menu
  entries, strings, help entries, feature hooks of an existing kind, icons (in
  the front end).
- **Not** possible yet: new workbenches (`WorkbenchId` is a closed enum), new feature
  kinds, option rows, new dialog row types (`FieldValue`), new `Session` events,
  new MCP tools. Each of those is a change to the core.

**Stability promises.** Command ids, group names, family names and string keys
are public names: journals, macros, MCP clients, stored ribbon pins and
shortcut overrides refer to them. A registered id is never reused for another
meaning; a renamed command keeps its old id as an alias (`Registrar::alias`).
Order keys are not a promise: plugins get `registry::LATE` (after every
built-in item) unless they give one. Plugin ids will carry a prefix
(`<plugin>.<id>`) once plugins exist, so they cannot clash with later built-in
ids; the registry already refuses duplicates.

**Security.** A plugin reaches the document only through the commands it
registers, which the `Session` drives (events in, `Cx` for the command, undo
checkpoints, journal steps). It gets no handle on the `Session`, the
workspace, files or the network from the registry. Compiled-in Rust code can of
course do anything its process can; real isolation needs the wasm component
route below.

## Feature kinds

`FeatureKind` stays a closed enum: it *is* the file format (externally tagged,
`format/`). This decision does not make kinds dynamic. It puts
the per-kind hooks that are not format-bound beside the command
(`registry::FeatureHooks`: kind tag, command, tree icon; `FeatureKind::tag`).
The typed per-kind code stays where it is: building (`build.rs`, `body.rs`),
the parameters of a kind (`params::fields`), dialogs (the command's own
`fields()`), tree rules (`doc.rs`). A test ties the registered hooks to the
format's list of kinds both ways.

A plugin-defined feature will need, later:

- **A format extension point**: a kind such as `{"Plugin": {"kind":
  "<plugin>.<name>", "version": n, "data": {...}}}` whose data the core keeps
  verbatim when the plugin is missing (the document opens, the feature shows as
  failed / unknown, and is written back unchanged), with its own data version,
  and a format version bump that introduces the variant.
- **A build hook**: `fn(&Data, &BuildInputs) -> Result<Shape, Error>` called by
  the update in order, with the same failure rules and naming hooks
  (`naming.rs`) as built-in features, and a content key for the incremental
  update (`update.rs`).
- **Parameter and reference hooks**: the numbers it exposes by path
  (`params::fields`), the features it refers to (`users_of`, `remap_ids`) so
  that delete, reorder, copy / paste and relations keep working.
- **Versioning**: plugin API version checked at registration, the plugin's
  own data version in the file.

## wasm

The web build has no dynamic loading. Plugins are therefore, in order:
compiled-in crates that the application lists after `BUILTIN` (works today on
every target: `registry::install(&[...])` before the first read); later wasm
components or scripts run in a sandbox, which only see the `Session` events and
state a front end sees. Native dynamic libraries (`dlopen`) are not planned:
they would differ by platform and bypass the security boundary.

## Licence

OpenKangal is AGPL-3.0-or-later with the owner keeping all rights through the
contributor assignment ([ADR-0004](0004-licence.md)). A compiled-in plugin is
part of the program and must be GPL-compatible. Whether an out-of-process or
wasm-component plugin may have another licence, and whether plugins in the
project's own repository need the contributor assignment, is not
decided here.

## What this decision does not deliver

No plugin loading, discovery, manifest, versioned API or sandbox; no plugin
workbenches, feature kinds, option rows or MCP tools; Tools > Options rows are
still one typed table (`options.rs`, `commands/options.rs`); the `Session`'s
immediate commands stay a `match` in `session.rs`; the tree icon of a kept
measure is still chosen by mode in `tree_icons.rs`.

## Consequences

- Adding a tool to an existing area touches that area's module (and its help
  and icon files); a new area is one module file plus one line in `BUILTIN`
  (and one in the app's icon list). See [DEVELOPING.md](../DEVELOPING.md) §4 and
  [design/registry.md](../design/registry.md).
- The tables are built once with a few allocations (about 130 commands,
  1 300 strings, 25 groups): negligible at start-up. String lookup became a
  hash lookup instead of a linear scan.
- The leaked slices of the registry live as long as the program; a test that
  builds extra registries leaks a few kilobytes each.
