# Sketch inference and arc dimensions

What is inferred while a line is drawn, the symbol it shows beside the
cursor, typed points that land on curves, the length and angle of an arc as
dimensions, Auto Constraint dimensions, and held or asked-for snaps.

## 1. Parallel and perpendicular while drawing

The Sketcher lines a new line up with the lines it is attached to:
drawn nearly square to the line it starts from, it becomes exactly
perpendicular and gets a Perpendicular constraint; drawn nearly along it,
Parallel. Here:

- **Guides.** The lines a new line may line up with are the lines at the
  point it starts (or ends) on: the line whose end or curve the click
  snapped to, and every line with an end exactly there
  (`sketch_tools::guides_at`). Profile uses the segment before (when it
  is a line) and, for its first segment, the lines at its first point.
  The H and V axes are not guides: Horizontal / Vertical cover them.
- **Rule.** `sketch_tools::infer_line` runs Horizontal / Vertical first
  (`smart_pick`; they win), then the guides: a direction within
  `SMART_ANGLE` of a guide's direction (either way) or of its normal,
  whose end lies within the snapping distance on screen of that exact
  direction, is taken; the nearest wins. The end moves onto the exact
  direction (kept along it, as Horizontal moves it), unless a coordinate
  was typed: then only a line exact within `TYPED_TOL` counts and nothing
  moves. A typed angle turns snapping off, as before.
- **Constraint.** `Inferred::constraint` gives `Parallel` or
  `Perpendicular` between the guide and the new line; it goes through
  `auto_constraint::admit` / `prune` (Line) or `auto_constraint::add`
  (Profile), so it never makes the sketch over-constrained or
  inconsistent, and the branch (`reversed`, `ccw`) is taken from the
  geometry.
- **Both ends snapped.** Nothing moves and nothing is inferred (as for
  Horizontal / Vertical).

### The symbol beside the cursor

`Command::hints` returns the constraints the next point would get where
the cursor is now (`Hint`: Horizontal, Vertical, Parallel, Perpendicular,
Tangent); `Session::hints` passes them on, none while Shift holds
snapping off. The viewport draws them as the constraint's own glyph in a
row beside the cursor, in the colour of the snap marker. Line and Axis
know the guides at their first point while the cursor moves (those at the
end only once it is clicked); Profile shows the tangency with an arc
before and the inferred direction of a line. Line also keeps the sketch as it
was at its first point and shows the tangency with a circle or an arc it
starts on or the cursor is on.

### Tangent joints of arcs and splines (`commands/smooth_join.rs`)

An arc or a spline whose clicked end lies on a line, an arc or a spline, at its
end or along it, and that leaves it in its direction by the rule of a
Profile's joints (`profile::smooth`: within `SMART_ANGLE` and the snapping
distance), gets a `Tangent` through `auto_constraint::add`. A spline gets it
when it is ended by a double-click, as its end directions change with every
point. Its first and last legs count as well as its own directions there: the
points farther on turn those by several degrees.

## 2. Typed points on curves and axes

A point given by typed coordinates gets the same coincidence a click
there gets: `sketch_tools::point_at` finds an exact sketch point first,
then a line, circle or arc the point lies on within the agreement
of typed values (`EPS`, relative to the coordinates), then the H or V
axis (`curve_at`). Every creation tool that resolves its snap with
`point_at` (Line, Axis, Rectangle, Circle, Profile, the shapes of
`sketch_shapes`, Infinite Line, Spline) has it; the coincidences go
through the solver check like clicked ones. Only a point whose two
coordinates were both typed gets the curve: a point placed by the cursor
with one coordinate, a length or an angle typed lands on a curve or an
axis by chance (a polygon's corner at angle 0, a line straightened onto
the H axis) and gets none, as a click whose point a lock moved gets no
coincidence with what the click snapped to.

## 3. Arc length and arc angle

The Constraint Definition offers, for one arc, its Radius / Diameter,
its Length (along the curve) and its Angle (the angle it spans).

- **Data.** The arc length is a `Length` whose `line` is the arc's curve.
  The arc angle is
  `ConstraintKind::ArcAngle { arc, value }`, radians, from the start
  counter-clockwise to the end, in (0, 2pi]. Its constraint type name is `Angle`.
- **Solver.** The angle is the `Angle` equation between the
  rays centre-start and centre-end (its residual wraps, so a sweep over
  pi is held too). The length is `kangal_solve::Kind::ArcLength`:
  `|start - centre| * sweep - d`, the sweep counter-clockwise in
  (0, 2pi], gradients through dual numbers.
- **Dialog.** `applicable` lists `c_length` and `c_arc_angle` for an arc
  after Radius and Diameter. The edit dialog shows the length without a
  Measure direction and the angle as an angle.
- **View.** Both are drawn along an arc around the arc's centre: the
  length just outside the arc, the angle inside it with the two radii
  drawn; a user's label position is kept around the arc's circle
  (`sketch_label`, radial frame).
- **Measure.** `constrain::sweep` and `measure` give the values a new
  dimension starts with; reference dimensions are measured the same way.

## 4. Auto Constraint dimensions

Auto Constraint takes Reference elements and a Constraint mode
(Chained / Stacked) beside the elements; with references it dimensions
the elements as well. Here (`auto_constrain::auto_dimension`), after the
geometric pass:

- References are lines of the sketch and the H / V axes (the box takes
  nothing else; a second pick removes one). With none, no dimensions and
  the mode row is greyed.
- The elements' points, each place once (joints shared, centres
  included). A point on a reference gets a coincidence with it. The
  others, each side of the reference apart, nearest first: Stacked gives
  each a `Distance` from the reference; Chained gives the nearest level
  its `Distance` and every point of a farther level a `DirectedDistance`
  (H or V) from a point of the level before. A slanted reference has no
  H / V measure: Chained is Stacked there.
- Circles get their diameter, arcs their radius.
- Every one goes through `auto_constraint::add` with its value measured
  now, so nothing moves and a dimension the sketch implies already (a
  point held level with another by a Horizontal) is left out.
- Symmetry lines: elements that mirror each other about one of them are made
  symmetric first, before any dimension.

## 5. Held and asked-for snaps

`Session::hold_snap` and `Session::force_snap` (`session/forced_snap.rs`):

- **Ctrl** holds the next point on the line or circle it is on when the key
  goes down, or on the straight line of a level, parallel, perpendicular or
  tangent segment (`Command::run_along`). Where another element or point is
  close along it, the point goes to the crossing. A snap to a point leaves
  nothing to hold. It holds for one point, and until the key is let go.
- **Right click** while a tool waits for a point: Nearest End Point, Middle,
  Centre or Crossing. The next click takes that point, however far away it is,
  with the coincidence a click there gives; a middle is held on its element
  only.
- Both work with snapping off (Shift), and are written to the journal before
  the point (`hold_snap`), so a replay places it the same way.
- **Right click while a segment is drawn** (Line, Axis, the lines of a
  Profile) also offers Parallel, Perpendicular and Tangent: the segment is
  aimed at the line (or axis) or the curve nearest to where the menu was
  opened, not only at those it is attached to. Its end moves along the
  direction, or is the point of contact (`geom2::touching_points`: circles,
  arcs, ellipses, splines); from a point on the curve it leaves along it. The
  click makes the constraint, checked by the solver. Where no line touches
  the curve a message says so (`session/aimed_snap.rs`, `Command::run_from`).

## 6. Lining up (`session/line_up.rs`)

An option, off: a point that snaps to nothing else takes the H or V of the
points of the sketch it is level with or above within the snapping distance
(both at once where two such lines cross), or goes onto a line drawn on past
its end or the circle of an arc. A dashed line leads to what it lines up with. On
a run the point gets the coincidence with the line or circle; level with a point
it is only placed, as nothing says the two belong together.

Lines the new one is not attached to: the contextual menu aims at any (§5).
Concentricity: a centre clicked on a centre is coincident with it.
