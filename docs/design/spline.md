# Design note: sketch splines

- **Code:** `kangal-geom/src/{profile,spline,prism}.rs`,
  `kangal-geom/src/intersect/ssi_extrusion.rs`, `kangal-kernel/src/base_tests/spline.rs`;
  `kangal-sketch/src/{spline,sketch}.rs` and `constrain/`,
  `kangal-cmd-sketch/src/commands/spline.rs`,
  `kangal-commands/tests/sketch/session_spline_tests.rs`; `kangal-mcp/src/state/sketch.rs`.

## 1. What the user does

The Spline tool sits in the Profile toolbar after the circles. Each click adds
an interpolation point; the curve through the points and the cursor follows
the mouse. A **double-click** ends an open spline. A click on the **first
point** closes it and ends the tool. Esc keeps what was drawn (a spline of two
or more points); a lone first point draws nothing. The whole spline is one
undo step.

Clicks snap like every Sketcher tool: a click on a line end makes the spline
point coincident with it, so a line and a spline can form a closed profile.

## 2. Data model

`Curve2` (the kernel's 2D curve, also the sketch's `SketchEntity`) has

| Variant | Fields | Meaning |
|---------|--------|---------|
| `Spline` | `points`, `closed`, `start_tangent`, `end_tangent` | The cubic B-spline interpolating `points` with chord-length parameters. `closed` runs on smoothly from the last point to the first. An open spline may carry a unit direction at its first or last point. |

The B-spline itself is never stored: `Curve2::spline_curve()` interpolates it
on demand (`profile::spline_through`, on `bspline::interpolate`). Storing the
points keeps the solver's unknowns the points the user placed, and a file holds
only what the user drew.

`Curve2`, `Seg`, `Surface` and the sketch `Element` are not `Copy`
(a spline owns a `Vec`).

### Parts

Constraints reach a spline's points through `Ref` parts:

- `Start`: the first point;
- `End`: an open spline's last point;
- `Through(k)`: point `k` of `points` (from 1) for every other point. A closed
  spline has `Start` and `Through(1..n)`.

`kangal_sketch::spline::point_refs` and `point_index` translate between the two.
When the tool appends a point, the old `End` becomes `Through(n-1)` and every
constraint that named it is renamed (`spline::rename_ref`); closing does the
same.

## 3. Solver (`constrain.rs`)

Every spline point is a solver point with two unknowns, so coincidence,
distance, directed distance and Fix work on it as on any point. The curve
between the points is not an unknown; a point **on** the spline curve has an
unknown place along it (§8).

A **Tangency** between a spline end and a line or arc that meets it there adds
no equation. After the solve, `spline::apply_tangents` sets the spline's end
tangent to the other curve's direction at the joint, oriented so the spline
continues the other curve; tangents no constraint sets are cleared. The
tangency thus holds exactly, but it does not take a degree of freedom.

## 4. Solids

A profile may mix lines, arcs and splines. Pad and Pocket sweep a spline into
an **extruded spline face**, `Surface::Extrusion(PlanarSpline)`: the B-spline
surface of degree `(3, 1)` `P(u, v) = O + c(u) + v·Z`. Its edges are
`Curve::Spline(PlanarSpline)` (the spline at the two heights) and straight
rulings.

Volumes and areas are exact: the divergence-theorem antiderivative is
integrated by Gauss quadrature between the curve's knots
(`measure::antiderivative`), so a closed spline prism has the volume
height × enclosed area to rounding.

### Intersections (§Intersections)

An extrusion is a cylinder over a planar curve, so `ssi_extrusion.rs` solves
in closed form, in the frame's plane, every pair whose other surface is also
"vertical":

- a plane perpendicular to `Z`: the spline at that height;
- a plane containing `Z`: rulings over the 2D line ∩ spline points;
- a cylinder with its axis along `Z`: rulings over 2D circle ∩ spline;
- another extrusion along `Z`: rulings over 2D spline ∩ spline, or coincidence.

Curve/surface and curve/curve intersections with spline edges go through the
same 2D reduction. So Pad, Pocket and the booleans of spline prisms with
planar solids (blocks, pads on their faces, pockets through them) work.

An oblique plane maps the spline onto it along `Z` (affine, exact).

A cylinder, cone or sphere in any other position is solved along the
spline's parameter (`ssi_extrusion_quadric.rs`,
[intersections.md](intersections.md) §5). A torus, another extrusion not along
`Z` and the cases that leaves undecided replace the extrusion by its exact
B-spline form over the heights the region spans
(`PlanarSpline::to_bspline`: degree `(p, 1)`, the profile's control points
lifted to both ends, weights kept, periodic when the profile is closed).
It has the same parameters (`u` the curve's, `v` the height) and the same
normal, so the marched curves the general method returns carry the
extrusion's own `uv`. Only a spline face lying partly on the other surface
(a straight run of the spline in a plane containing `Z`) is still refused
with `IsectError::Uncertain`. Tests (`base_tests/spline.rs`): a cam plate with a
cross hole, an oblique hole, a ball dimple, a countersink cone, an O-ring
torus and a spline slot extruded across it, each by unite, subtract and
intersect with the volume identities.

## 6. MCP

`get_state` lists a spline element with its `points`, `closed` and tangents;
an extruded spline face is `"extruded_spline"`, a spline edge a list of
points. `run_command "spline"` followed by `sketch_point` clicks and
`sketch_double_click` draws one; refs name interior points `point_<k>`.

## 7. Offset

Offset takes splines and ellipses, alone or in a chain with lines and arcs,
and spline or ellipse edges of the solid (`curve_offset.rs`). The offset of
such a curve is not a spline, so the copy is a spline through points of the
exact offset, refined until it stays within 0.001 mm. Refused with a reason:
a distance that reaches the radius of curvature (the copy would fold,
`err_offset_fold`), a fit that needs too many points (`err_offset_fit`), an
edge that gives no curve (`err_offset_edge`). At corners the fitted copy is
cut where it crosses the neighbour's offset (`geom2/rails.rs`).

The Offset constraint of such a link holds every point of the copy on the
exact offset of the source at its place between the copy's ends
(`constrain/free_curve.rs`), so the copy follows the dimension and the source.

All equations of one link share the source curve built for a set of values
(`constrain/curve_cache.rs`): the solver's central differences build one curve
per value moved, not one per equation. A copy has at most 240 points.

## 8. Trim, point on a spline, tangency

Trim, Quick Trim and Break cut splines: a piece is a spline fitted to the
curve within the same tolerance (`geom2/free.rs`), and constraints on the old
points go to the piece that has them (`commands/modify/spline_refs.rs`). The
fit uses no tangent at a cut end: the solver clears every end tangent no
constraint sets (§3), so a piece that needed one would leave the curve at the
next solve.

A point coincident with a spline's curve, and a line or circle tangent to it
anywhere along it, are solver equations with one unknown place on the curve
(`Kind::Numeric` of `kangal-solve`). A tangency at a spline end still sets the
end tangent (§3).

## Not built

Fillets / chamfers along spline edges; an extruded spline face lying partly on
another face (a straight run in a plane containing `Z`). Control points, their
weights, tangents and curvature at points and the run on of a spline in Trim are
described in [sketch-options.md](sketch-options.md).
