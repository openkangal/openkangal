# Pad and Pocket along a reference direction

The Pad and Pocket dialogs have a Direction box under "More": with
"Normal to profile" cleared, the profile is extruded along a line, an edge
or the normal of a plane, and the lengths are measured along that
direction. The result is an oblique prism.

## Data

`Extrusion.direction: Option<Reference>`. Absent: along the
sketch normal. The reference is a line, a straight edge, an
axis, or a plane or planar face (its normal). It is remapped with the
other references when features are copied, and it is a dependency of the
feature (`FeatureKind::depends_on`).

## Geometry

`prism_along(plane, regions, h0, h1, dir)` (`crates/kangal-geom/src/prism.rs`):
the caps are
the profile moved by `h0 * dir` and `h1 * dir`. Side faces:

- a line sweeps a plane spanned by the line and `dir`;
- an arc or circle sweeps an elliptic cylinder: the extrusion of the
  ellipse cut by the plane normal to `dir` (exact rational B-spline,
  `Surface::Extrusion`), so tangency and naming stay as for a straight
  prism. A whole circle gives two half faces (pieces 1 and 2 of its Side
  name), each ellipse with the half's middle at parameter π so no face
  wraps a seam on a spline surface (as GSD Extrude does);
- a spline sweeps the extrusion of its projection along `dir` onto the
  plane normal to `dir`.

A plane oblique to an extruded face (the face an oblique boss stands on)
cuts it in the profile curve mapped onto the plane along the extrusion
direction: an affine map of the control points, exact
(`PlanarSpline::on_plane`, `intersect::ssi_extrusion`), so the booleans of
an oblique pad or pocket with planar faces are exact.

`prism` is `prism_along` with the plane normal. The direction is flipped
to the sketch normal's side; the Reverse Direction flag still turns it.
Face names are the same as a straight Pad's, so later features keep their
references when a direction is set or cleared.

## Refusals

- A direction lying in the sketch plane: `err_direction_in_plane`.
- A limit that leans less than 1 degree from the direction. Every type of
  limit is measured along the direction
  ([extrude-ends.md](extrude-ends.md) §3).
- A pick that has no direction (a point, a curved face) is refused in the
  box: `err_ref_not_direction`.

## Check against the reference

`crates/kangal-commands/tests/reference_values/cases/k3_pad_oblique_direction.json`: a 40 x 20 pad
10 long along (1, 0, 1); the reference measures 5656.854 mm3, 6 faces.

## Tests

- `kangal-geom` `prism::tests::oblique_prisms_of_lines_arcs_circles_and_splines_are_valid`
- `crates/kangal-commands/tests/defeatured_parts.rs::an_oblique_boss_and_an_oblique_hole_along_a_line`
- `crates/kangal-commands/tests/reference_values.rs` case `k3_pad_oblique_direction`
