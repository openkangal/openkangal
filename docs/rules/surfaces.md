# Surfaces and curves

**Belongs here:** curves in space, surfaces, joins, free-form shapes, judging of skins.
**Not here:** the plies laid on them ([composites](composites.md)).

**Where:** `kangal-cmd-surface`, `kangal-form` (form finding), `kangal-cage` (cage), operations in `kangal-kernel`;
tests in `kangal-commands/tests/surface`. Notes: [design](../design/README.md#surfaces-and-free-form-shapes).

## The standard

| Of | What holds |
|---|---|
| Joins | Position, tangent or curvature, as chosen; what was reached is told as a number, not as a promise |
| Accuracy | An approximation says how far it is off, and is never told as exact |
| Direction | Which side is outside can be seen and turned |
| Preview | Handles in the view and values in the window are the same thing |
| Refusal | Where the surface folds or tears, shown at the place |
| Judging | Stripes, combs and colours come from the exact surface |

## With every change

- [A new command](fitting-together.md#a-new-command), with its block.
- Tried on imported patches, on closed ones, on ones with a pole or a kink, and turned over.
- A solid made from the skin afterwards: closing or thickening it is the real test.

## Tests

`tests/surface/*`; kernel tests of `gsd_*`; `every_face_edge_and_vertex_of_a_sheet_has_a_name_that_resolves_to_it`.

## Who else is touched

Solids cut or closed by a skin, plies, sheet metal from a solid, tool paths over free forms, meshes of shells.

## Judged here

- Two surfaces that seem to meet and do not: say the gap. Healing is a step of its own, never hidden in another.
- A new kind of surface: is it a way of an existing one (sweep, sections, fill)? Then it is a choice there.
