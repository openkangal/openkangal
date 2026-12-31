# Design note: infinite lines, Bisecting Line, Centered Parallelogram, Keyhole Profile, Connect

- **Code:** `crates/kangal-sketch/src/sketch.rs` (`Element.infinite`,
  `Sketch::add_infinite`, `set_infinite`, `INFINITE_HALF`),
  `constrain/` (the own equations of an infinite line, Fix on it),
  `kangal-model/src/projection.rs` (`PLANE_LINE_HALF`, `is_plane_line`), and in
  `kangal-cmd-sketch/src/commands/`: `infinite_line.rs` (`InfiniteLine`,
  `Bisecting`), `centered_parallelogram.rs`, `sketch_shapes.rs`
  (`Kind::Keyhole`, `keyhole`), `connect.rs`.
- **Stored:** `Element.infinite` (see `docs/format/kpart.md`).
- **Tests:** `crates/kangal-commands/tests/sketch/session_sketch_lines_and_connect_tests.rs`; unit
  tests in `infinite_line.rs`, `centered_parallelogram.rs`, `connect.rs`;
  `session_projection_tests.rs::an_edge_and_a_plane_intersect_to_a_point_and_a_line`.

## 1. The infinite line element

Infinite Line is a line without ends. Here it is an ordinary
`Line` element with the flag `infinite`. Its two stored points lie
`INFINITE_HALF` (100 m) either side of where it was made, so every piece of
code that works on segments (picking, drawing, intersections, distance to a
curve, snapping onto it) works on it unchanged, and 100 m is far beyond any
part drawn in a sketch.

What the flag changes:

- `Element::points()` is empty: no end points to pick, snap to, drag or
  constrain. Constraints refer to the curve only.
- `Sketch::profile_elements` leaves it out: it is never part of a closed
  profile, whatever its role.
- The view does not fit to it (`viewport.rs`, sketch bounds).
- The solver (`constrain::Model::new`) gives it two own equations: the
  distance between the stored points stays, and the first point keeps its
  place along the line (a directed distance from the origin measured along
  the line). The line keeps the two freedoms of an unbounded line (where it
  lies, how it is turned) and can become fully defined. Fix on an infinite
  line puts both stored points of the moment on the line.

`Sketch::set_infinite` turns a line into an infinite one: it re-centres the
points about the middle and drops constraints on its ends.

## 2. Infinite Line command

One command, `line_infinite`, in the CREATE menu. Its settings window
offers three choices: Horizontal, Vertical, Through two
points (the choice is remembered in `ToolMemory::infinite_line_kind`).
Horizontal and Vertical take one click and get the matching constraint;
Through two points takes two. The value bar fields H and V place each
point. A click that snapped onto a point or curve gives a coincidence of
that point with the line (through `auto_constraint::add`, so a redundant
one is left out).

## 3. Intersect 3D Elements of a plane

A reference plane meets the sketch plane in an unbounded line.
`PLANE_LINE_HALF` is `INFINITE_HALF` and the made line is marked infinite
(`project_3d.rs` on OK; `projection::update` and `is_plane_line` when the
link updates).

## 4. Bisecting Line

Two clicks on lines. The infinite line through their crossing along the
sum of the unit directions from the crossing towards each click: it halves
the angle between the clicked sides. Parallel lines give the line midway between them. No
constraint ties it to the two lines; it can be dimensioned or constrained afterwards.

## 5. Centered Parallelogram

Two clicks on lines, then a corner. The corner `p` is written as
`o + a d1 + b d2` (`o` the crossing, `d1`, `d2` the line directions), and
the corners are `o ± a d1 ± b d2`. Made: four sides in a closed chain, two
construction diagonals, a construction point at the middle of both
diagonals and on both lines, side 1 parallel to the first line and side 2
to the second. Two freedoms are left: the two side lengths.

## 6. Keyhole Profile

A member of the Shapes family (`Kind::Keyhole`): centre of the large arc,
centre of the small arc (Length and Angle in the value bar, as for
Elongated Hole), a point on the small arc, a point on the large arc (or a
typed Radius each). Two lines parallel to a construction axis from the
large centre to the small one, a small arc about the small centre on the
far side, a large arc about the large centre; tangent at every joint. The
large radius must exceed the small one, and the large arc must not reach
the small one (the lines meet the large circle at `sqrt(R^2 - r^2)` along
the axis, which must stay short of the small centre). The prompt says why
a radius is refused.

## 7. Connect

Two clicks on open curves (lines, arcs, open splines, elliptic arcs), each
near the end to join. Arc: the arc leaving the first curve's end along its
tangent and ending on the second end; coincidences at
both ends, Tangency to the first curve. Spline: a spline from end to end,
coincident with both; with Tangency continuity, Tangent constraints on both
ends (the spline's end tangents then
follow those curves, `spline::apply_tangents`). The connection is one undo
step.

## 8. Limits

- Connect has curvature continuity (`ConstraintKind::SameCurvature`: the handle at the spline's end keeps the direction in the solver and
  takes the curvature of the other curve after it) and a tension (the length
  of the handle against the neutral one). An arc tangent at both ends with a free radius is not offered; here the arc is tangent to the first curve and
  only touches the second.
- An infinite line has no Length (no ends); Trim, Break and Corner on it
  treat it as a 200 m line.
- The infinite line's stored length is 200 m: a part larger than that
  would see its ends.
