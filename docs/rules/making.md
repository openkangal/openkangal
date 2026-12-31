# Making: manufacture, cost, tool paths

**Belongs here:** can this part be made, in which way, at about what price; supports, nesting, orders for a shop, paths and
programs for machines, moulds. How metal or melt behaves while it is made is a [study](analysis.md).

**Where:** `kangal-cmd-make`, `kangal-make` (checks and cost), `kangal-paths` (paths, writer and reader of programs);
tests in `kangal-commands/tests/making`. Notes: [manufacturability](../design/manufacturability.md),
[tool paths](../design/tool-paths.md), [sheet order](../design/sheet-order.md).

## The standard

| Of | What holds |
|---|---|
| Check | Points at the face and says the rule, the limit and the value found |
| Shop | Limits come from the table of the person's shop, not from the code |
| Cost | A rough price with what it is made of; what was assumed is said (a part without a material) |
| Program for a machine | Every program is read back and followed; what it leaves and what it hits is shown before the file is saved |
| Safety | Fast moves only at a height that is clear; each program begins with everything it needs and trusts nothing left in the control |
| Raw piece | Its size is as told, whatever the cells of the picture |

## With every change

- [A new command](fitting-together.md#a-new-command).
- A new path: followed by the reader over the raw piece, deepest cut and rest compared with the solid.
- In millimetres and inches, with the part turned on the machine.
- A new way of making: check, cost, shop table and the overview of all ways know it.

## Tests

`tests/making/*`, `kangal-paths` (`every_hole_is_made_once_on_a_short_way`, `every_cut_goes_down_the_same_flank`),
`kangal-make/src/tests`.

## Who else is touched

Flat patterns, materials (price, strength), drawings, the cost block of a design graph.

## Judged here

- A path that may break a tool or hit a clamp is weight 1, also when the picture looks right.
- The words of one control: a row in the table of controls; a control that works otherwise: a plugin.
