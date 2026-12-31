<!-- Written by tools/guide.py from crates/kangal-mcp/src/map/aims.json: change that file, not this one. -->

# Parameters

Named numbers, formulas, design tables, rules and checks that drive a part.

**Begin.** add_parameter, set_formula and set_parameter do it without a dialog; list_parameters names every number of the document.

**Tools.** `tool_sets {"on": "parameters"}` lists those that are not in the first set.

**Limits.**

- A formula takes units: 5mm, 30deg; a bare number is mm or degrees.

## Commands

Each runs with `run_command`; `abilities {"at": command}` tells the keys of its dialog.

**Part Design › WIREFRAME › Repetition and Law**

- `know_law`: A named formula of a parameter t, or the distance between two curves, that other tools follow

**Menus**

- `document_units`: Gives the document units of its own, kept in its file
- `formula`: Lists the parameters of the part, adds user parameters and gives any parameter a value or a formula that drives it
- `know_design_table`: A table of sizes (configurations) that drives parameters: one row is active and sets them
- `know_rule`: Conditions that set parameters: if ... { name = value } else { ... }
- `know_check`: A condition that should hold, shown green or red in the tree
- `know_all_checks`: Asks all checks of a part, or of every part of a product, and lists those that do not hold
- `know_equal`: Makes numbers of the part equal and keeps them so: one parameter drives them all
- `know_inspector`: Shows what a parameter is computed from, what follows it, and what another value would change
- `know_sizes`: Searches sizes of the part within limits for the least mass or surface, or for a wished volume

## Recipe: A bore driven by a parameter

```jsonl
open_file {"path":"flange.kpart"}
add_parameter {"kind":"Length","name":"Bore","value":25}
set_formula {"parameter":"Hole.1\\Diameter","formula":"Bore"}
set_formula {"parameter":"Pad.2\\FirstLimit\\Length","formula":"Bore + 5mm"}
set_parameter {"parameter":"Bore","value":30}
list_parameters {}
save_file {"path":"flange_sized.kpart"}
```

The boss follows the bore: with a bore of 30 mm, it is 35 mm high. `list_parameters` lists every number that a formula can
control.

## Then

[Find the best size](best_size.md), [Draw a part](part.md), [Shapes by blocks](blocks.md), [Macros and plugins](automate.md). More: [the chapter of the guide](../parameters.md).
