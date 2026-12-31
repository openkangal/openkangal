# Design note: Sketcher relimitations, shapes, line and circle kinds, Auto Constraint

- **Code:** `crates/kangal-cmd-sketch/src/commands/relimit.rs`,
  `commands/sketch_shapes.rs` (`Kind::Parallelogram`),
  `commands/point_coordinates.rs` (`PointCoordinates::circle`),
  `commands/tri_tangent.rs`, `commands/line_kinds.rs`,
  `commands/auto_constrain.rs`; value bar formulas in
  `kangal-model/src/params/mod.rs` (`Document::typed_value`) and `kangal-app/src/value_bar.rs`.
- **Tests:** `relimit.rs` unit tests; `session_ellipse_tests.rs`
  (`close_and_complement_act_on_the_selection_or_the_clicked_arc`,
  `a_parallelogram_is_closed_with_parallel_sides_and_pads`,
  `circle_using_coordinates_makes_a_dimensioned_circle`,
  `a_tri_tangent_circle_touches_three_elements_that_stay`,
  `a_cam_profile_of_bi_tangent_lines_and_normals`,
  `auto_constraint_ties_a_selected_outline_in_one_undo_step`); unit tests
  in `tri_tangent.rs`, `line_kinds.rs`, `auto_constrain.rs`;
  `params/tests.rs::a_typed_value_reads_parameters_by_name`.
- The tools make ordinary element kinds; nothing extra is stored.

## 1. Close and Complement (MODIFY, Trim family)

The relimitations are Close (an arc becomes its circle, an
elliptic arc its ellipse) and Complement (the arc is replaced by the rest of
its circle).

- Both act at once on the arcs selected before the tool starts (other
  elements in the selection are left alone); with no arc selected the tool
  waits for a click on one. A click on anything else does nothing.
- **Close** keeps the element id, so constraints on its curve and centre
  (radius, tangency, concentricity, semi-axes) stay. Constraints that name
  its `Start` or `End` are removed: a circle has no ends.
- **Complement** keeps both end points where they are; the arc now runs
  from the old end to the old start (counter-clockwise storage), so the two
  references swap and every constraint on them is remapped
  (`modify::map_refs`). The coincidences on the ends therefore still hold. A
  Fix of the curve is taken again at its new shape (`on_current_branch`).
- One undo step per run.

## 2. Parallelogram (CREATE, Rectangle family)

Three clicks: the first side's two corners, then the third corner; the
fourth is `a + (c - b)`. Four lines closed by coincidences, opposite sides
parallel (`Parallel { reversed: true }`). Value fields as Oriented
Rectangle for the first side (Length, Angle); a typed Length becomes a
Length dimension, a typed Angle an angle from the H axis (shared helper
`typed_angle`, also used by Oriented Rectangle and Ellipse). A third corner
on the line of the first side is ignored.

## 3. Circle Using Coordinates (CREATE, Circle family)

The Point by Using Coordinates dialog with one more field, the circle radius
(`cc_radius`, zero or less ignored). OK makes the circle and a Radius
dimension; its centre is dimensioned as the point would be (H and V from
the axes, or horizontal and vertical distances from a reference point; a
polar centre is not held).

## 4. Tri-Tangent Circle and Bi-Tangent Line

Both are found by the sketch solver, not by closed formulas, so every pair
of curve kinds the solver can make tangent works (lines, circles, arcs,
ellipses) and the result is exactly what the kept constraints hold. The
solve runs on a scratch copy of the sketch that holds only the clicked
elements, each under a Fix, plus the new circle or line: nothing drawn
before moves. The start guess comes from the clicks (the points of the
curves nearest them: their circumcircle for the circle, the segment
between them for the line), and the tangency branches (`side`) are read
from the guess, so the clicks choose among the solutions. No
solution near the clicks: the prompt says so and the tool starts over.

## 5. Line Normal To Curve

Start point (snapped or clicked), then the curve: the line ends at the
foot of the perpendicular (on a circle, on the side clicked; an arc the
normal misses is not taken). Constraints: end on the curve, Perpendicular
to a line or through the centre of a circle or arc, all through
`auto_constraint::add`.

## 6. Auto Constraint

A dialog with the Elements box (filled by the selection) and a Tolerance.
OK finds what the elements already have within the tolerance: ends that
meet (Coincidence), centres that meet (Concentricity), lines within about
0.5° of an axis (Horizontal / Vertical), arcs joining a line or an arc
smoothly (Tangency). Every one goes through `auto_constraint::add`, so a
constraint the others imply is left out and the sketch never becomes
over-constrained. Run again, it adds nothing.

## 7. Value bar formulas

A value bar entry that is not a plain number (with or without a unit, or
arithmetic on numbers) is read as a formula: parameter names are allowed
and read at their values now (`W / 4`). Nothing is kept, as with a typed
number. The decimal comma is only replaced for plain numbers, so a comma
still separates a function's arguments.

## 8. Differences and related notes

- Centered Parallelogram, Keyhole Profile, Bisecting Line and Infinite
  Line: [sketch-infinite-line.md](sketch-infinite-line.md); Fix Together:
  [sketch-fix-together.md](sketch-fix-together.md).
- Auto Constraint dimensions from reference elements, chained or stacked
  and symmetry lines: sketch-inference.md §4.
- Value bar entries typed before a mode switch stay typed where the new mode
  has the same field.
- Circle Using Coordinates has its radius as a field of the dialog.
