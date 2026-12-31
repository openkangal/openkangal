# The application itself: settings, units, view, interface, selection

The screens of an established CAD program offer dozens of refinements, and many of its
tools are not shown at first. This note holds the rules that OpenKangal follows for this
side of the program and says where each area is described. The established program was
studied for behaviour only; names and texts here are our own.

## 2. Principles

1. **Stored values never change.** Files keep mm, radians and SI-based values;
   a unit is a way of showing and typing. A typed unit always wins
   (`2in`, `1' 3 1/2"`, `0.5 kN`).
2. **A setting is a declared row**: key, page, group, kind, default, range,
   help, and what it needs to take effect (at once, new documents, restart). The window,
   the search, the reset, the export and the MCP access come from the declaration; each
   workbench crate declares its own pages, so a small build shows only what it has.
3. **Three layers:** built-in default, values given by an administrator (may
   lock a row; a locked row says so), the user's own value. A document property (material,
   part unit note) is not a setting.
4. **Hidden is not missing.** A tool that has no button is found by the search,
   the command list and the customize window, which says where it is and can place it.
5. **Quiet defaults.** A user sees no change until choosing one.
6. View, interface and selection state belong to the session or to the user's
   preferences, never to the part, except named views and selection sets, which are saved
   with the document.
7. Everything is a command or a session event, so that agents and macros reach it.
8. **What is easier here stays.** Our own improvements (one ribbon, tool search,
   pick boxes that never refuse to be empty, live preview, value bar, formulas in
   any cell) remain the default; the other way may be offered as a setting. The
   simple case never needs more clicks than before.
   There is one fixed interface: no user levels or styles that change which
   tools exist or how the program is laid out.
9. Computer, browser and touch screens get the same settings; a row that one of them
   cannot honour is not shown there.

## 3. The four areas

| Area | What it covers | Note |
|---|---|---|
| View and display | render styles, camera, several views, named views, live section, appearance, light, accuracy | [view-display.md](view-display.md) |
| Settings and units | the Options window, unit systems, decimals, administrator values, export and import | [options.md](options.md) |
| Interface | toolbars and tabs, command list, look, tree, documents, mouse, macros | [interface-customize.md](interface-customize.md) |
| Selection and organisation | traps, neighbours, filters, search, selection sets, groups, templates | [selection.md](selection.md), [feature-templates.md](feature-templates.md) |

The options of single commands are in [general-options.md](general-options.md).

## Not built

- Printing a view and video export of it.
- Photo-like rendering with materials and environments.
- Annotated views and markers.
