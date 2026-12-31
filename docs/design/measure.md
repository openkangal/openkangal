# Measure Item and Measure Between

The two everyday measuring tools. Both open their dialog at once with
selection boxes (an empty selection is no error), update their readings with
every pick and store nothing in the part. The values come from the exact
B-rep geometry, never from the display mesh.

| Layer | File | Content |
|---|---|---|
| kernel | `crates/kangal-geom/src/measure/mod.rs` | `curve_length`, `edge_length`, `face_properties`, `solid_properties`, `Measured` |
| kernel | `crates/kangal-geom/src/measure/distance.rs` | `closest(Target, Target) -> Closest`, `surface_candidates` |
| kernel | `crates/kangal-geom/src/measure/unbounded.rs` | `closest_unbounded(Unbounded, Unbounded)`: points, infinite lines and planes |
| kernel | `crates/kangal-geom/src/measure/section.rs` | `area_moments`: the second moments of area of a flat face |
| kernel | `crates/kangal-geom/src/measure/thickness.rs` | `Walls`: the wall at a place of a face, the thinnest of a face |
| core | `crates/kangal-model/src/measure/{detail,wall}.rs` | the rows of these, and what a curve, a face or a sheet is made of |
| core | `crates/kangal-model/src/measure.rs` | `Element` (a selection resolved against the build), `item`, `between`, `between_in`, `distance`, `Selection`, `infinite`, the readings per kind, the cached `solid_properties` |
| core | `crates/kangal-cmd-general/src/commands/measure.rs` | `MeasureItem`, `MeasureBetween` (the dialogs) |
| core | `crates/kangal-core/src/command/mod.rs` | `Overlay`, `Command::overlay`; `Session::overlay` |
| app | `crates/kangal-app/src/viewport/mod.rs` | draws `Session::overlay` (points, line, label) |
| MCP | `crates/kangal-mcp/src/state/mod.rs` | readings in the dialog JSON (`value`, `unit`, `approximate`), `state.overlay`, exact `solids[].volume` |

## Boxes and picks

Measure Between's first pick fills the first box and makes the second
active; every further pick replaces the second element (one element measured against others in turn), until a click on a box makes it active.
The boxes always name the two elements the reading is between: a
box holds a pick only while its element resolves, a face whose name gives no
pick shows its feature, and a box that loses its element (emptied, or gone
after an update) takes the reading with it.

## Readings

| Element | Readings |
|---|---|
| point (vertex, sketch point) | coordinates |
| line | length, direction, start, end |
| circle / arc | radius, diameter, length, centre, axis direction, arc angle (arcs) |
| ellipse | length (numeric), semi-axes, centre |
| intersection curve | length (numeric) |
| planar face | area, perimeter, normal, centre of area |
| cylindrical face | radius, diameter, axis direction, point on the axis, area |
| conical face | half angle, apex, axis direction, area |
| spherical face | radius, diameter, centre, area |
| toroidal face | major and minor radius, centre, axis direction, area |
| body | volume, surface area (outer skin), cavity area (closed voids only), centre of gravity |
| plane feature | origin, normal |

A body's surface area is its **outer skin**: the faces of each lump's outer
shell. The walls of closed voids inside the material (a pocket sealed by a
later pad, the other shells of a lump) are left out of it and read as their
own row, Cavity area, shown only when there are voids. The reference measures a body this way (on a body with a sealed cavity it gives the
outer skin; the area of Measure Inertia cannot be read through automation).
The kernel keeps both (`SolidProperties::area` and `cavity_area`), so MCP
and the dialog agree.

Measure Between: minimum distance, its X / Y / Z components (second point
minus first), the two closest points, the angle where it is defined (two
lines or axes of cylinders and cones, two planes or planar faces, a line and
a plane; 0 to 90 degrees) and a note when the elements touch or cross.

Every row also says how it was obtained: `Reading { approx }` (shown with
`~`) and an Accuracy row, Exact or Numeric.

## Wall thickness

A face of a solid clicked in the view reads the wall behind the clicked place
(`Session::click_sub_at`; without a place, as from the tree, there is no such
reading). The place is put on the exact surface, and a straight line runs from
it against the outward normal to the first face it crosses
(`SolidDistance::first_crossing`: exact meeting of line and surface, held
against the trim of the face); a face it only touches or runs along is no
crossing. That is the thickness **across**. Where the sides lean the **ball** is
the better word for how thick the wall is: the largest ball inside the material
that touches the face at the place. Starting from the ball as wide as the way
across, the nearest point of the skin to its middle gives a smaller one,
`r = |q - p|^2 / (2 (q - p) . d)`, until none lies inside (Ma, Bae and Choi 2012).
Between two planes at the angle `a`, at the distance `x` from the line where
they meet, across is `x tan a` and the ball `2 x tan(a/2)`. The ball has its row
only where it differs.

The thinnest wall of the face is looked for on a grid of its parameters, then by
steps halved around the thinnest place. It is a search: a thin spot narrower
than the grid can be missed, and the help says so. Sides whose normals are
farther from opposite than a cosine of 0.8 are no wall there, else each face
with a sharp edge had the thickness 0.

**One number for every place** (`Walls::ball_at`, `across_at`; for a picture of the whole
skin). The bare ball is stopped beside a sharp outer edge by the face round the corner: at
the distance `x` from the edge of a plate it reads `2 x`. On the narrow top of a wall the
way through reads its height. When the ball is touched from more to the side than 60
degrees off opposite, the lesser of two walls is taken: straight through at the place, and
straight through behind what touched the ball. The rounds at the foot of a rib touch from
about 40 degrees off opposite, so the heap under it keeps its ball. In the corner of two
walls, and at the foot of a box, both ways straight through run along a wall and would tell
its length. There a third reading counts when it is less: the ball at the first place away
from the edge, on either of the two faces, that nothing stops from the side. An edge that
reaches into the material (the inner edge at the foot of a box) is the other side of a wall,
not a face from the side: the lesser wall behind its two faces is taken, and never less than
the ball. In the corner
of a box with walls of `t` it is `(4 - 2 sqrt 2) t`.

Preparing a body charts all its faces, so the reading is made with the preview
(it may be stopped and taken up again) and kept while the body stays the same.
A kept measure holds an element, not a place on it: it has no wall reading.

## Area moments

A flat face reads, under More, its two main second moments of area, the axes
they are taken about through the centre of area, and the polar moment. Green's
theorem turns `x^2`, `y^2` and `xy` over the area into integrals along the edges
(the table in `measure/section.rs`), exact along lines and circles. Without the
holes, only the loop round the largest area is taken.

## What it is made of

Read off the representation, under More. A closed direction repeats its first
control points in the file; they are counted once. Spans are the pieces between
knots that differ. Trimmed: an edge of the face leaves the borders of its
surface, or the curve is less than its whole. Closed along a direction: stored as
such, or its two borders are one curve, as those of a tube with open knots.

The least radius of a curve of points (`curve_marks`) and of a free-form face
(`gsd_ops::most_bent`, with a tenth of its readings) stands first, with its place.
A face that bends ever more towards a point, or has too many pieces to be read at
once, says so in place of a number.

## Exact and numeric

**Lengths.** Lines and circles in closed form. Ellipses: Gauss–Legendre pieces,
doubled until two results agree to 1e-12 relative (there is no closed form):
numeric. Intersection curves: chords of points refined onto both surfaces,
extrapolated (Richardson), until two refinements agree to 1e-9: numeric.

**Areas, centres of area, volumes, centres of gravity.** A face is a region
of its surface's parameter plane bounded by its loops (unwrapped as in
`uv.rs`, pole segments included; the loops come from the booleans' face
charts so seams, poles and holes are handled once). With `N = P_u × P_v`,
Green's theorem turns every surface integral `∬ g du dv` into
`±∮ M dv` with `M(u, v) = ∫_{u₀}^{u} g(s, v) ds`; pole segments have
`dv = 0`. The integrands are `|N|` (area), `(P − c)|N|` (first moments of
area), `(P − c)·N / 3` (volume by the divergence theorem) and
`½ (P − c)ₓ² Nₓ`, ... (first moments of volume), `c` a point near the solid
to keep rounding small. `M` is integrated in `s` by 8-point Gauss–Legendre
pieces of at most π/8 (one piece on a plane, where `g` is a polynomial of
degree 2); the loop integral by 8-point pieces along each co-edge's exact
curve (`dv/dt = P_v·C'(t) / |P_v|²`, the parametrisations being orthogonal).

On an extruded side only the flux is a polynomial; its area goes with the speed
of the profile, a square root. The pieces along `u` are found once for the face
(`measure/inner.rs`): every knot span is halved until the length of each piece
no longer changes by 1e-14 of the whole. One piece for a whole parabola was
7e-6 off.

The result is **exact** when the loop integrand along every co-edge is a
polynomial or a low-degree trigonometric polynomial of the edge parameter,
which the fixed quadrature integrates to rounding error — the same number a
closed form would give (tests: 1e-13 relative against closed forms):

- every analytic edge (line, circle, ellipse) on a plane;
- lines, circles and ellipses (plane sections) on a cylinder;
- iso-parameter edges on cones, spheres and tori (generators, parallels,
  meridians: `u` or `v` constant along the edge).

Otherwise it is **numeric**: intersection curves (a marched edge is
integrated one skeleton piece at a time), and circles that are no
iso-parameter curve of a cone, sphere or torus (a tilted plane cut). Numeric
faces are integrated again with every piece split in two until all moments
agree to 1e-10 relative (at most 16 splits); the stated accuracy is 1e-9
relative (`NUMERIC_TOLERANCE`).

Two things keep the loop integrand smooth inside every Gauss piece, so that
numeric faces agree after one or two levels:

- **The tangent of a marched edge is exact.** `MarchedCurve::eval` puts the
  point of the true curve in the plane through the chord point `x(t)` normal
  to the chord `c`; it moves along the curve's tangent `T = n_a × n_b` with
  `c·dy/dt = c·dx/dt`, so `dy/dt = T (c·dx/dt)/(T·c)` (`eval_d1`). A
  central difference (two more refinements per point) would carry the
  refinement's noise into `dv/dt`, and torus and cylinder faces would run to
  16 splits.
- **Pieces end where an edge crosses a knot line of a B-spline face.** The
  parametrisation of a free-form face may turn at a knot though the surface
  is smooth (a loft through sections spaced unevenly: `P_u` changes
  direction at the section). There `u(t), v(t)` along the edge have a
  corner, and Gauss pieces across it converge only like `1/n²`. The
  crossings are found by bisection on the projected parameters between the
  edge's samples and every piece is split there.

Which is which for Pad and Pocket on lines, arcs and circles: every planar face, every cylindrical side, and so
every body volume, surface area and centre of gravity, is **exact**. Faces
bounded by marched curves (booleans of cylinders of unequal radii, spheres off
axis, ...) and the tilted sphere caps are **numeric**.

## Closest points

`closest` collects candidates of every kind and keeps the nearest (an exact
one wins a tie with a numeric one):

- point / curve: projection within the range (closed form for lines,
  circles);
- point / face: the critical points of the distance on the surface in closed
  form (`surface_candidates`: projection on a plane; near and far point on a
  cylinder, sphere; the two generator projections and the apex on a cone; the
  near and far points of both tube circles in the axial plane on a torus; a
  ring of points where the minima form a circle) that lie in the face
  (`FaceChart::contains`, exact near the boundary), and the projections onto
  the face's edges;
- curve / curve: closed form for two segments; otherwise the local minima of
  the distance from one curve to the other along it (a continuous function),
  from samples (64 per turn) polished by golden section, both ways round;
  curves at constant distance (coaxial circles) are recognised first;
- curve / face: the curve's ends, the face's edges, the crossings of the
  curve with the surface inside the face (`curve_surface_in`: distance 0),
  the local minima of the distance along the curve;
- face / face: every edge of each against the other face; points of the
  surfaces' intersection inside both faces (`surface_surface` in the overlap
  of the two bounding boxes: distance 0); alternating projections from points
  spread over each face (interior critical pairs, e.g. a sphere above a
  plane). Every eighth round is followed by a Newton step of the whole round
  (`leap`): two balls 1e-3 mm apart come nearer by 0.03 % a round, and stopping
  there gave eight times the distance.

A distance is **exact** when it is computed on analytic geometry and every
iteration converged to rounding level (golden section to 1e-12 of the
interval, alternating projections to steps below 1e-13); an intersection
curve or ellipse involved, or an iteration that did not converge, makes it
numeric. The search for local minima samples the curves (64 per turn, 32
along a segment): a minimum narrower than one sample interval could in
principle be missed; boundary candidates are always complete.

A sketch axis is unbounded; it is measured as a segment 10 m each way from
the sketch origin (`measure::AXIS_HALF_LENGTH`).

## Selection modes

Measure Between has two selection mode lists, **Selection 1 mode**
and **Selection 2 mode** (`f_m_selection_1`, `f_m_selection_2`, a `Choice`
row before each box; `measure::Selection`). Two modes are
offered:

- **Any geometry** (default): the element as it is bounded, as above.
- **Any geometry, infinite**: the unbounded geometry the element lies on
  (`measure::infinite`):

| Element | Taken as |
|---|---|
| point (vertex, sketch point, reference point) | the point |
| straight edge, sketch line, reference line, axis | its infinite line |
| circle or arc (edge or sketch) | its centre |
| planar face, plane | its infinite plane |
| cylindrical or conical face | its axis |
| spherical face | its centre |
| other curves and faces (ellipse, spline, intersection curve, torus, swept or extruded face), body | as it is bounded |

Two unbounded elements are measured in closed form
(`kangal_kernel::measure::closest_unbounded`, always exact): point to point,
line, plane; two lines (parallel: the offset; skew: the common
perpendicular); a line and a plane (parallel: the offset, else they cross);
two planes. The angle is that of the lines and plane normals, as in Any
geometry. Where many pairs are closest (parallel axes or planes) the first
closest point is on the first element's boundary (a point of its first edge,
projected onto the axis), so the line drawn in the view lies by the part.
A point or a plane feature is unbounded in either mode. An unbounded line
against an element that stays bounded (the other box in Any geometry, or a
torus) is measured as a segment `AXIS_HALF_LENGTH` each way from its point
by the part.

The modes used last start the next Measure Between (`ToolMemory`, not
saved). A kept measure stores no mode: Keep measure is
offered only while both modes are Any geometry, and a kept measure reopens
without the mode lists.

The usual measure of a circle in the infinite mode is the whole circle; here it
is the centre (what an Arc center mode would give), which is what the axis
distances of holes need. Other usual selection modes (Picking point,
Point only, Edge only, Surface only, Picking axis, Intersection, Edge
limits, Arc center, Center of sphere, Point on curve, Point on surface) are
not offered.

## Sketch elements in Part Design

Measure Between (`SelFilter::MeasureGeometry`) and Measure Item
(`SelFilter::Measurable`) take the lines, circles, arcs and points of the
sketches shown in Part Design (`SelItem::Element` of a sketch that is not
edited, `takes_sketch_elements`: the view picks the element under the
cursor, not the sketch; construction elements are not shown there). The box
shows `Pick::Element`; a kept measure stores it as `Reference::Element`.
`SelFilter::Geometry` (a Hole's limit) does not take them.

## Overlay

The core describes what the view draws while a measure runs
(`command::Overlay`: points, segments, labels in model coordinates;
`Session::overlay`); the app projects and draws it on top of the model, the
MCP state reports it as `overlay`. Measure Between: the two closest points
joined by a line with the distance at its middle. Measure Item: the main
value beside the element (the radius of a circle, cylinder or sphere, a
length, an area, a body's volume at its centre of gravity).

Depth: the overlay stays on top, but a segment is sampled (24 points) with the
same ray test that hides vertices and edges when picking (`Viewport::point_hidden`:
a face of a visible solid nearer than the point; not in wireframe). Where a
solid is in front the line is dashed and dimmed, and an end dot or tick that is
hidden is dimmed, so the witness points make the depth clear. The label stays
solid.

## Chain and fan (`commands/measure_chain.rs`)

After the second element every further pick is measured from the first one (a fan,
as before). With **Chain** under More the second element becomes the first of the
next distance; the distances stay in the view (`Chain::links`) and their sum is a
row. Emptying the first box starts over. With Keep measure each distance becomes a
measure of its own, all in one undo step.

## Keep measure

A **Keep measure** check box at the end of both dialogs (Part Design only;
`f_m_keep`). OK with it checked adds the feature `Measure.N`
(`FeatureKind::Measure(MeasureDef)`: mode, references,
`selection`, `reach` and `axes`; [general-options.md](general-options.md)) in
the In Work Object, a body or a geometrical set, as the reference elements go
(`Document::add`), as one undo step, and selects it. The references are the
boxes' items as stored references (`transformation::reference_of`): a face,
edge or vertex by topological name, a plane or reference element or body by
id (`Reference::Plane` names any feature), a frame part. A sketch point
(Sketcher) cannot be kept, so the row is not offered there; keeping an empty
box is refused (`err_measure_keep_empty`).

- **Update.** A measure runs after the update walk (`build::measures`, called
  by `build_cached`): its references resolve against the final model into `Build::measures`; a lost reference fails
  it (`err_measure_lost`, the red mark, Update Diagnosis) and nothing else.
  It is not cached: it only reads shapes. The session computes the readings
  in the decimals of the options (`Session::kept_measures`, refreshed after
  every update and on OK of Options).
- **Tree and view.** A row under its body or set with the Measure Item or
  Measure Between icon; its label (the dialog's overlay: points, line,
  value) is drawn in the view while the feature is shown, in the selection
  colour when selected, not while its own dialog is open. Hide / Show,
  Properties, Delete (also with the features it measures, which it depends
  on), Copy / Paste and Deactivate work as for any feature.
- **Double-click** opens Measure Item or Measure Between on its references
  (`MeasureItem::edit`, `MeasureBetween::edit`); OK redefines it with the modes, the
  kind of distance and the axis system it was kept with (no Keep row while
  redefining); switching the mode starts a new, unkept measure.
- **MCP:** `get_state.measures` (name, mode, the readings as dialog rows);
  `run_command measure_*`, `set_field f_m_keep true`, `ok` keeps one.

Not offered: updates of a kept measure one by one, and parameters for each value; here every value is
recomputed at every update and none is a parameter.

A formula can read a kept measure: [values.md](values.md).

## Ribbon

Measure Between and Measure Item are one family, Measure (`fam_measure`), in
the INSPECT group of Part Design (`tb_inspect`, the family is its one large
button) and in the Sketcher's INSPECT group (`tb_tools_2d`, in the group menu:
its one large button stays Sketch Analysis so the Sketcher ribbon keeps
within 1280 points). It is the same family in both groups, so the command
used last is current in both.

## Not built

- The selection modes that only narrow what can be picked.
- Copying the values (the text in the dialog is selectable).
- Measuring 3D geometry from inside the Sketcher (only the sketch's own
  curves and points are offered there).
