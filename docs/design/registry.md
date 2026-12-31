# The registry: tables by registration

Why and where the boundary is: [ADR-0007](../adr/0007-plugin-boundary.md). This
note is the mechanics. The modules are in the `kangal-cmd-*` crates, one per workbench, above the core that holds
the registry ([ADR-0009](../adr/0009-commands-above-the-core.md)).

## 1. Pieces

| Piece | File | What |
|---|---|---|
| `Module` | `kangal-core/src/registry.rs` | `{ name, register: fn(&mut Registrar) }` |
| `BUILTIN` | `kangal-commands/src/modules/mod.rs` | The built-in modules in registration order: the only list that names them |
| a module | `kangal-cmd-<workbench>/src/modules/<name>.rs` | `register`: commands, groups, items, families, menus, strings, help, feature hooks; its strings table `TEXT` |
| help table | `kangal-cmd-<workbench>/src/help/<name>.rs` | The module's `ToolHelp` entries (same name as the module) |
| `Registrar` | `registry.rs` | What `register` writes into; `finish()` sorts, assembles and checks |
| `Registry` | `registry.rs` | The immutable result; `registry()` builds it once (`OnceLock`) |
| `BuiltIn`, `Openers` | `registry.rs`, filled in `kangal-commands/src/install.rs` | The built-in modules and the five commands the session opens on data. `kangal_commands::install()` gives them to the core once at program start; reading the registry before that panics |
| a small build | `kangal-core/src/registry/partial.rs` | A program without some workbenches (`BuiltIn::partial`): names that lead to what was left out are dropped instead of reported, and the workbenches of the missing document kinds stay, empty |
| accessors | `workbench.rs`, `i18n.rs`, `help.rs`, `ribbon.rs`, `command/mod.rs`, `workspace.rs` | The functions front ends call (`commands()`, `command_info`, `workbench`, `quick_access`, `ribbon_end`, `navigation`, `view_bar`, `no_document`, `file_commands`, …, `tr`, `help::entry`, `ribbon::defaults`, `command::create`, `workspace::runs_without_document`) read the registry |
| icon modules | `kangal-app/src/icons/<name>.rs`, `icons/mod.rs` | `register(&mut IconRegistrar)`: `r.icon(id, draw)`; `icons::BUILTIN`, `icons::icons()`, `icons::check()` |

A module is named for an area (`shell` holds the window texts no tool owns), and
follows the tool library's tables: a module, its help file and its icon file
share one name.

## 2. What a module registers

```rust
pub fn register(r: &mut Registrar) {
    // A command: id, workbench, default shortcut, factory, order key.
    r.command(Cmd::new("pad").on(PD).create(|_| Box::new(PadCommand::default())).order(360));
    // A ribbon group of a workbench (or QuickAccess / Navigation / Selection / NoDocument).
    r.group(Group { name: "tb_sketch_based", place: Place::Ribbon(PD, "tab_tools"),
                    order: 30, large: &["pad", "pocket", "shaft", "hole"] });
    r.item("tb_sketch_based", 10, "pad");           // r.palette_item for a toggle
    r.family("tb_profile", Family { name: "fam_arc", commands: &["arc", "arc_3pt"] });
    r.mode_family("fam_arc");
    r.menu(Menu::File, 60, "export");
    r.tree_menu(90, TreeMenuEntry::Command("define_in_work_object"));
    r.alias("element_standard", "element_toggle");
    r.feature(FeatureHooks { kind: "Pad", command: Some("pad"), tree_icon: "pad" });
    r.help(crate::help::part_design::ENTRIES);
    r.strings(TEXT);  // &[(key, English, Turkish)]
}
```

A module may place a command of another module (Measure sits in both INSPECT
groups; Update sits in the quick access bar): the registry checks that the
command exists, not who owns it.

## 3. Order

Every command, group, item, menu entry and tree menu entry has an order key;
the registry sorts by (key, registration sequence). The built-in modules use
steps of ten, so there is room between two entries. This order is that of
`commands()`, the ribbon, the menus, the tool library and TOOLS.md, the MCP lists
and the shortcut editor. An entry without a key gets
`registry::LATE` and comes after every built-in one. Strings and help entries
have no order (looked up by key); `help::entries()` is in registration order.

Composed bars are derived: the view bar is the commands of the navigation
groups as a palette; `common_toolbars()` is quick access, navigation and
selection groups in that order.

## 4. Checks

`Registry::problems()` lists everything wrong (see ADR-0007 §3 for the list).
`registry()` panics with it in a debug build; tests
(`crates/kangal-commands/src/core_tests/registry_tests.rs`:
`the_built_in_modules_register_without_problems`, and one
test per check in `the_checks_find_each_kind_of_problem`) keep it empty.
English-only strings are allowed but counted
(`english_only_strings_do_not_grow`). The app checks its icons the same way
(`icons::check()` in `App::new`, `icons::tests`). `FeatureHooks` are tied to the
format's list of kinds both ways (`every_feature_kind_of_the_format_has_hooks`).

## 5. Cost

One build at the first read, with the strings in a hash map, so `tr` is a hash
lookup; the assembled slices are leaked (`Box::leak`) so the accessors keep
their `&'static` signatures. It takes about a millisecond with every check
(`building_the_registry` in `crates/kangal-commands/tests/timings`, ignored, run with
`--ignored --nocapture`).

## 6. Modules that are not built in

`registry::install(&[module])` adds modules after `BUILTIN`; it must run before
the first read (it returns false and changes nothing afterwards). A front end
that ships compiled-in plugins calls it first thing at start-up. Tests use it
in their own test binaries (one process each), so the extra module never
reaches other tests: `kangal-commands/tests/registry_module.rs` and
`kangal-mcp/tests/registry_module.rs` install `tests/support/dummy_module.rs`
(one command with its ribbon group, strings and help) and find it in the
ribbon, the tool search, the help and TOOLS.md text, the shortcuts, the
session and the MCP `list_commands` / `get_tool_help` / `run_command`, with no
change to a central file.

## 7. Still central (deliberately)

- The session's immediate commands (Undo, the views, Delete, toggles…): a
  `match` in `Session::start` / `enabled` / `checked`; plugin commands are
  interactive (`Cmd::create`).
- The settings of the core are fields of the typed `Options` struct; other crates
  declare theirs as rows ([options.md](options.md), "Declaring a setting").
- Typed per-kind code of features: build, parameters (`params::fields`),
  tree rules, the format description (`format.rs`).
- `WorkbenchId` is a closed enum; `MODE_CYCLE_KEY` and `shortcuts::KEYS` are
  key tables, not tool tables.
- The tree-only icons (part, body, plane, axis, parameters) are drawn in
  `tree_icons.rs`; the kept measure's tree icon follows its mode there.
