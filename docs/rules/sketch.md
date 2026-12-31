# Sketch

**Belongs here:** outlines in a plane, dimensions and constraints, text and projected curves.
**Not here:** curves in space ([surfaces](surfaces.md)).

**Where:** `kangal-sketch`, `kangal-solve`, `kangal-cmd-sketch`; tests in `kangal-commands/tests/sketch`.
Notes: [design](../design/README.md#sketcher).

## The standard

| Of | What holds |
|---|---|
| Drawing | Click, click, done: a line needs no dialog. Values can be typed while drawing |
| Constraints | What the program adds by itself is seen before the click and can be switched off |
| Solving | Dragging stays fluid at 300 constraints (one solve well under 16 ms). A value typed moves as little as possible |
| Trouble | A clash names the constraints that fight each other; nothing is thrown away in silence |
| Colours | Free, fixed, in conflict and wrong are told by one fixed set of colours |
| Leaving | A sketch that is open or crosses itself can be left; the feature that needs more says what it needs |

## With every change

- A new element or constraint: solver, drag, trim, mirror, copy, projection, colours, tree, file, drawing of its sign.
- The recipe is in [DEVELOPING, 4](../DEVELOPING.md#4-recipes).
- Tested by degrees of freedom left, not only by places.

## Tests

`tests/sketch/*`, `unsolved_sketches.rs`, `every_constraint_kind_is_satisfied_after_solving`,
`every_sketcher_command_is_in_exactly_one_group`. A test asks for what must hold (the length, the angle), not which of
two equal solutions came.

## Who else is touched

Every sketched feature, sheet metal outlines, patterns at points, cut views, and saved files that hold solved places.

## Judged here

- The outline jumps to another solution when a value changes: weight 3, for the part above it breaks.
- One more kind of ready outline: first a template or a macro; a command when several trades draw it.
