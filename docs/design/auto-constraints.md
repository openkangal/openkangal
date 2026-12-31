# Design note: automatic constraints in the Sketcher

- **Code:** `kangal-cmd-sketch/src/auto_constraint.rs` (`add`, `admit`, `prune`,
  `replace_implied`, `tangent_line`), `kangal-sketch/src/constrain/mod.rs` (`joint`,
  `settle_keeping_radii`), `kangal-core/src/session_projection.rs` (`snap_hit`,
  `snap_ref`), `kangal-cmd-sketch/src/commands/{sketch_tools,sketch_shapes,profile,
  spline,trim,modify,constraint}.rs`, `kangal-sketch/src/geom2.rs`
  (`tangent_points_from`, `common_tangents`).
- **Tests:** `kangal-commands/tests/sketch/session_sketch_auto_tests.rs`,
  `kangal-commands/tests/sketch/session_projection_tests.rs` (snapping to the solid).

## 1. What the user sees

While drawing, the Sketcher adds the constraints that the clicks make
obvious:

| Click | Constraint added |
|---|---|
| On a sketch point (end, centre, origin) | Coincidence with that point |
| On a line, circle or arc of the sketch, or on the H or V axis | Coincidence of the new point with that curve (point on curve) |
| A line end on a circle or arc where the line nearly touches it | Coincidence on the curve and Tangency; the end is moved to the exact contact point |
| Both line ends on circles or arcs, nearly touching both | The common tangent of the two, with both Coincidences and both Tangencies |
| A line within 2 degrees of level whose end is within the snapping distance of level | Horizontal or Vertical (not when made tangent, not when an angle was typed; typed coordinates only when they line up exactly) |
| A Profile line clicked along the end direction of the arc before it (within the snapping distance) | Put onto that direction, Tangency |
| A Profile three point arc leaving along the segment before it | Tangency |
| A Profile closing on its first point where the last segment arrives along the first one's direction and either is an arc | Tangency at the closing joint (left out when the other constraints imply it) |
| A Profile segment that comes out exactly level (its end snapped, or the closing segment) | Horizontal or Vertical, solver-checked |
| On a corner or an edge of the solid | Nothing: the point is only placed there |
| Typed value in the value bar | Its dimension |

"Nearly touches" means the exact contact point lies within the pick
distance of the click (`cx.pick_tol`, at least `ON_CURVE`).

Snapping works on screen, not in degrees alone: a line is made level
only when it is within 2 degrees of level *and* straightening it moves
its end by no more than the snapping distance (`cx.pick_tol`, the snap
radius in pixels over the zoom). Zoomed in, a line drawn 1.6 degrees off
over 35 mm is about 1 mm off level and stays as drawn; zoomed out, the
same click is straightened. A smooth Profile joint is judged the same
way: the turn at the joint moves the far end of the segment by no more
than the snapping distance. Typed values have no cursor, so they count as
level or smooth only within `TYPED_TOL` (1e-4 mm), which is an exact
line-up for any real input. The 2 degree test alone would straighten typed
and zoomed-in lines that are meant to be slanted.

Editing tools add the constraints that keep what they made connected:

- **Quick Trim** joins every new end to the element that cut it: a
  Coincidence with the cutting element's end or point when one lies there
  (a tangent line's end on a trimmed circle becomes an end-to-end joint,
  and the line's Tangency then acts at that joint), otherwise a Coincidence
  of the end with the cutting curve. Constraints on the centre and the curve
  of a trimmed circle or arc (radius, concentricity, tangency) stay on every
  remaining piece. A Fix of a circle becomes, on each piece, a Fix of the
  centre and a Radius dimension of the old radius.
- **Corner** and **Chamfer** cut the two elements back and remove their
  shared end. What else held that corner (the construction diagonal of a
  Centered Rectangle, a dimension to the corner, an end on an axis) is not
  dropped: a construction point stays at the corner, on
  both elements' carriers, and those constraints move onto it, so a
  rounded centred rectangle stays centred and fully defined. Nothing is
  added when only the two ends' own coincidence held the corner, except
  for a typed Chamfer in the modes First and Second Length or Angle and
  First Length: its lengths are Distance dimensions from that
  corner point to the bevel's ends, so the point is always kept, where
  the two carriers cross. The default mode, Angle and Hypotenuse, writes
  the bevel's Length and its Angle to the first element. The mode is a
  settings row of the running tool (`sk_chamfer_mode`), remembered for the
  session (`ToolMemory::chamfer_mode`); nothing about it is saved: the
  dimensions are what the file keeps. A point
  held on a line or circle stays on it when that element is only cut back
  (Corner, Chamfer, Trim): the constraint is on the carrier, not on the
  piece; when an element is split into pieces (Break, Quick Trim) it
  follows the piece it lies on. Break leaves a construction point at each
  break, both piece ends coincident with it.
- **Translate, Rotate, Scale** have the usual options. Translate:
  Keep internal constraints (on) and Keep external constraints (off);
  Rotate and Scale: Constraint conservation (off), the external half.
  Internal constraints (all references inside the selection) stay on
  moved elements and are copied to duplicates while they hold. External
  ones (a reference outside the selection, the origin or an axis): kept,
  a dimension is measured again on the moved geometry or the copy and
  keeps its tie; a geometric one stays only while it is met, a Fix never
  moves along. Off, every external tie of what moves is dropped (Symmetry
  keeps its axis ties).
- **Constraint** (quick) between two lines: parallel lines get a Distance
  that keeps them parallel by itself (as an offset; a Parallelism
  comes with it only to the H or V axis); lines that are not parallel get
  an Angle. **Constraints Defined in Dialog Box** offers Distance for two
  lines only when they are parallel (or that distance exists already).
- **Contact** and coincidences with a circle move the circle and keep its
  radius.
- **Constraints Defined in Dialog Box** offers Coincidence for two lines or
  a line and an axis. The solver has no line-on-line equation, so it is
  stored as two point-on-line Coincidences (the second line's ends on the
  first, or the line's ends on the axis). The dialog shows it ticked when
  both exist, and unticking removes both. After OK the selection is cleared.

The H and V axes are snap curves like the sketch's lines: a click
near an axis lies on it, with the grid point on the axis when grid snap is
on. Typed points get the same: an exact sketch point, else the curve or axis
they lie on ([sketch-inference.md](sketch-inference.md)).

### A stronger constraint replaces the weaker one

The user's own constraint may imply a point-on-curve Coincidence that is
already there. Examples: a Midpoint of a point that was clicked onto the
line, a Coincidence of two points one of which lies on a curve, a
Concentricity of circles whose centres lie on the H axis, or a Fix of a
point on an axis. `replace_implied(sketch, new)` takes such coincidences out
(the latest first) while the sketch is more blamed than without the new
constraint, and only when each removal makes it less blamed. Any other
constraint is never touched. The new constraint always stays. This runs
after the dialog's OK and after a quick Constraint.

## 2. The solver's check

A constraint the user did not ask for must never make the sketch worse.
Every automatic constraint goes through one of two paths in
`auto_constraint`:

- `add(sketch, kind)` puts the constraint on the current branch
  (`on_current_branch`), drops it when it says nothing (`meaningful`: a
  curve on a curve, a point on its own element's curve, a reference with itself) or exists already, then solves a
  copy with it. It is left out when the solver reports it redundant or
  conflicting, when the solver blames more constraints than before (it may
  blame another member of the dependent set, e.g. the point-on-axis
  coincidences of both ends when a Vertical joins them), or when the sketch
  becomes inconsistent and was not before.
- `admit` + `prune`, for tools that also add the user's typed dimensions in
  the same step (`TwoPoint`: Line, Rectangle, Circle, Axis): the automatic
  constraints are added in their usual order (so files and journals keep
  their constraint order), the typed dimensions after them, then `prune`
  takes automatic ones out, the latest first, while the sketch has more
  blamed constraints (redundant + conflicting) or is inconsistent where it
  was not without them. Snapping's Horizontal / Vertical yields first, then
  tangencies, then snaps; the typed dimensions always stay.

The sketch is solved for each check; sketches drawn by hand are small, and
each check is one solve of a copy.

## 3. Tangency at a joint

`constrain::joint` finds where two tangent elements meet: an end of each
made coincident, or an end of one put on the other's curve by a
point-on-curve Coincidence. In both cases the Tangent constraint becomes the
first-order angle equation at that point (`tangent_at_joint`), which keeps
the contact at the line end through edits instead of letting the line slide
along the circle. Splines are excluded.

## 4. Keeping radii

`constrain::settle_keeping_radii(sketch, id)` runs after a Contact or a
dialog Tangency / Coincidence: it solves a copy with temporary Radius
constraints on the circles and arcs involved (not linked ones) and, when
that copy is not inconsistent, takes its geometry. The circle moves to
touch; only when nothing else can satisfy the contact does the radius give
way (the ordinary solve).

## 5. Snapping order and the solid

`Session::snap_hit`: sketch points, then sketch curves and the H / V axes
(`SnapTarget::Curve`, reach `tol.max(ON_CURVE)`), then solid corners, then solid edges, then the
grid. `snap_ref` hands a tool a reference only for sketch points and curves.
A corner or an edge of the solid only places the point: no projected
element, no link, no constraint. A projection with a
Coincidence made from the snap could make the sketch inconsistent at once,
for example a circle's rim on a projected edge.

## 6. A pending pick

A command that keeps an item selected as its own pending pick says so with
`Command::holds_pick`: Constraint, Contact, Trim/Quick Trim with a first
pick, and every dialog with picked objects (Edge Fillet, Chamfer, the
sketch Corner/Chamfer, the sketch transformations). `Session::cancel`, which
also runs when another command starts, clears the selection for such a
command. So the new start cannot take the stale pick as its first one,
and a cancelled dialog leaves nothing selected.

## 7. Limits

- Not inferred: concentricity, and lining up with lines the
  cursor passed over; here point-on-point, point-on-curve, tangency at a
  line end, Horizontal / Vertical, and parallelism / perpendicularity with
  the lines attached at a line's ends are inferred
  ([sketch-inference.md](sketch-inference.md)).
- A snap to the solid is not kept associative through a hidden projection; here the user projects edges explicitly with Project 3D
  Elements when the sketch must follow the solid.
- Arcs and splines infer tangency with the element they start or end on, as
  Profile's segments do ([sketch-inference.md](sketch-inference.md)).
