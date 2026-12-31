# Design note: Fix Together (rigid sets in the sketch)

- **Code:** `crates/kangal-sketch/src/sketch.rs`
  (`ConstraintKind::FixTogether`), `constrain/` (`rigid_parts`,
  `rigid_equations`, `held_by_set`, the set handling in `solve_once`),
  `kangal-cmd-sketch/src/commands/fix_together.rs`.
- **Tests:** `crates/kangal-commands/tests/sketch/session_sketch_lines_and_connect_tests.rs::fix_together_moves_a_key_rigidly`.

## 1. What it does

Fix Together makes a set of elements one rigid body: the set keeps
its shape and may still move and turn as a whole. It leaves three
freedoms (two of position, one of turn), which other constraints can
remove. The command is a dialog with one selection box (Elements) and OK;
the selection when it starts fills the box, an empty box does nothing.

## 2. Stored data

`FixTogether { elements, values }`: the curve references of the elements,
and for each the unknowns at the moment the set was made (the same layout
`Fix.values` uses). `on_current_branch` fills `values` when the constraint
is made.

## 3. Equations

The solver adds two auxiliary points `A` and `D` (a frame) and one
equation `|AD| = L`, where `L` is the span of the stored geometry (at least
1 mm). Each stored point `q = (x, y)` of an element maps to

    p = A + x / L * (D - A) + y / L * perp(D - A)

which is linear in the unknowns of `A`, `D` and `p`: two linear equations
per point. With the frame starting where the set already is (`A`, `D`
from the stored geometry and the current turn), the system starts solved.

Per element kind:

- line: both ends; circle: centre, and the radius stays;
- arc: centre and start; the end lies on the stored ray (an auxiliary
  point carried by the frame, the end on the line from the centre through
  it): the radius follows from the start;
- ellipse: centre and major end, minor size fixed, arc ends on their rays;
- point: the point; spline: every through point;
- infinite line: the line passes through two moved stored points.

## 4. Constraints inside the set

Coincidences, tangencies, dimensions between elements of the set say
nothing the set does not already hold, and solving them too would report
them as redundant. `held_by_set` finds constraints whose references all lie
in a driving set and `solve_once` skips them, except those that place or
turn the set (Horizontal, Vertical, Fix, directed distances), which still
act on it. A dimension inside the set whose value disagrees with the
measured geometry is reported as conflicting rather than silently ignored.

## 5. Chosen differences from the usual way

- The set is not shown as one constraint symbol; here it is listed like any
  other constraint and deleted in the same way, which frees the elements.
- Changing a dimension that lies inside a set does not move the set's
  geometry (it is reported as conflicting); it stays so until the set is deleted.
