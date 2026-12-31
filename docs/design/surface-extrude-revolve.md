# Surface Extrude and Revolve (open profiles)

The two sweeps of the surface tools, **Extrude** and **Revolve**. A sketch's profile,
open or closed, is swept into a sheet that lives in a geometrical set
([open-bodies.md](open-bodies.md)). Profiles of other curves than a whole
sketch are in [surface-options.md](surface-options.md) §3, limits up to an
element in §14.

Code: `kangal-geom` `profile.rs` (`find_paths`), `body/extrude.rs`
(`extrude_sheet`); `kangal-kernel` `revolve_sheet.rs` (`revolve_sheet`);
`kangal-model` `surface_sweep.rs` (feature data, build); `kangal-cmd-surface`
`commands/surface_sweep.rs` (dialogs), `modules/generative_shape_design.rs`
(registration, text), `help/generative_shape_design.rs`; `kangal-app`
`icons/generative_shape_design.rs`.
Tests: `kangal-geom/src/body/extrude/tests.rs`,
`kangal-kernel/src/revolve_sheet_tests.rs`,
`kangal-commands/tests/surface/session_surface_sweep_tests.rs`, MCP
`an_agent_extrudes_and_revolves_open_profiles_into_surfaces`, GUI
`kangal-app/src/app_surface_sweep_tests.rs`.

## 1. Open profiles

`find_paths(curves, tol)` cuts a sketch's curves into **paths**:

- lines, arcs and open splines joined where their ends meet (within the
  sketch tolerance) make chains; a chain that comes back to its start is
  closed;
- a circle and a closed spline are each a closed path of one edge;
- points are left out; construction elements and the sketch axis are not
  given (`Sketch::profile_elements`);
- a point where three or more curve ends meet is a **branch**: refused
  (`PathError::Branch`, core `err_gsd_branch`, the elements named);
- no curve at all is refused (`err_gsd_no_curves`).

A path is travelled so that its lowest curve runs forward; paths come in
the order of their lowest curve, so faces and names are stable when the
sketch is drawn in another order.

Solid features are untouched: Pad, Pocket, Shaft, Groove still read
`profile::find_loops` / `regions` and refuse an open profile with
`err_open_profile`.

## 2. Surface Extrude

Data (`SurfaceExtrude`): `sketch`, `first` (Limit 1, along the
direction), `second` (Limit 2, against it), `reversed`, `mirrored` (Limit 1
on both sides), `direction` (`Option<Reference>`: none is the sketch
normal; a reference or sketch line, a straight edge, a plane or planar face
for its normal, an axis). Parameters `FirstLimit\Length`,
`SecondLimit\Length`.

Kernel `extrude_sheet(plane, paths, dir, h0, h1)` sweeps every path from
`-second` to `first` along the unit direction (a point `p` goes to
`p + dir·h`). Each edge of a path sweeps one face; the straight edge swept
by the point between two edges is shared, so a chain is one connected
piece, a closed path a tube without caps, several paths several pieces
(shells) of one sheet.

| Edge | Along the normal | Oblique |
|---|---|---|
| line | plane | plane |
| arc, circle | cylinder | ruled rational B-spline (exact) |
| spline | extrusion surface | ruled B-spline (periodic for a closed spline) |

A whole circle swept obliquely is cut into two half arcs (a ruled
B-spline face cannot wrap round with a seam); its two faces are pieces of
the circle's `Side` name. Faces are oriented `travel × direction`; the
result passes `check_sheet`.

Refused: a direction in the sketch plane (`err_gsd_dir_in_plane`), limits
that give no length (`err_gsd_extrude_limits`), a direction element that
gives no direction (`err_ref_not_direction`).

## 3. Surface Revolve

Data: the shaft's `Revolution` (sketch, axis element or reference line,
axis-system axis, edge or cylindrical face, angles, reversed); `thin` is
never set. The axis and the two angles are resolved as a Shaft's
(`revolution::axis`, `start_plane`: the sketch plane turned back by Angle 2,
then the sum). A sketch line used as the axis is not part of the profile.

Kernel `revolve_sheet(plane, paths, origin, dir, angle)`: the faces a
Shaft's profile edges sweep (line: plane, cone or cylinder; arc: sphere or
ring torus) without caps.

- A point of a path on the axis is a **pole** (a cone's apex, a sphere's
  pole); a piece lying on the axis sweeps nothing.
- A full turn closes each face around; its profile edges at angle 0 are
  seams. A half circle from pole to pole gives a closed sphere, a whole
  circle off the axis a torus closed both ways.
- Refused: a path crossing the axis (`err_revolve_crosses_axis`, the
  element named), a path touching the axis **between** two curves that both
  sweep a face (`err_gsd_revolve_touches_axis`: the faces would meet at
  that point only, a non-manifold vertex), an arc or a circle
  that only touches the axis (`err_revolve_spindle`, as Shaft; an arc whose
  circle reaches past the axis is turned, revolve.md §4).

## 4. In the core

Both are geometry features (`is_geometry_feature`): their result is a
sheet keyed by the feature (`Build::geometry`, `Step::Geometry`), shown,
picked, named and measured like an Extract's. They live in a geometrical
set: the set in work, else the last set, else a new `Geometrical Set.1`
(`Document::add`, open-bodies.md §6), never in a body. The profile sketch
stays shown (GSD does not consume it).

Faces are `Side` of the sketch element that swept them (`Extrude.1\Side.3`);
edges and vertices are named by their faces. The cache key holds the
sketch's key, so an edit of the sketch (closing it, adding a curve,
moving a point) rebuilds the surface; deleting the sketch without its
children leaves the surface failed with `err_ref_missing`.

A Sub reference (an edge as direction or axis) is looked up in the body
that holds it as it is at this point of the update (as an Extract's
elements).

## 5. Dialogs and ribbon

Extrude (`gsd_extrude`): Profile box, Direction box (empty: the sketch
normal), Limit 1, Limit 2 (hidden with Mirrored extent), Mirrored extent,
Reverse direction, the note row. Revolve (`gsd_revolve`): Profile box,
Axis box (filled with the sketch axis when the sketch has one, else it
waits), Angle 1, Angle 2, Reverse direction, the note row. Both open at
once; empty boxes wait; a sketch selected before fills the Profile box;
the preview is the sheet; OK refuses with the note's reason.

Both stand in the SURFACES group of Surface Design, which is Part
Design's SURFACE ribbon. It is chosen in the workbench switcher.

## 6. Not built

A sheet as the direction or axis of a Shaft or a Pad: sheets are not operands
of solid features.
