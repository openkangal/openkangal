# Surfaces and wireframe (Surface Design)

The surface area of OpenKangal: what it stands on, the features it makes and
the rules that hold for all of them. The details are in the notes named below.

## 1. What the kernel gives

- Surface kinds `Plane`, `Cylinder`, `Cone`, `Sphere`, `Torus` (ring tori),
  `Extrusion` (planar B-spline along a direction), `Sweep` (the fillet face)
  and rational B-spline surfaces ([nurbs-face.md](nurbs-face.md)), with exact
  closed-form intersections between the analytic kinds and a marcher for the
  rest.
- Curve kinds `Line`, `Circle`, `Ellipse`, `Intersection` (marched), `Spline`
  (planar B-spline) and `Bspline` (3D B-spline).
- Open bodies: sheets, wires and points, with their checker, display and
  picking ([open-bodies.md](open-bodies.md)). A result that is not a solid is a
  body keyed by its own feature, so shapes, names, picking, references and
  Measure take it as they are.
- Fitting, skinning, the Coons patch and offsets of free-form faces
  ([surface-fitting.md](surface-fitting.md)).

## 2. Curve and primitive features

**Sphere and Cylinder** (`gsd_primitive.rs`) are sheets. Sphere is a meridian
arc revolved by `revolve_sheet`: the whole sphere, or parallels and meridians.
Its axis is the z axis of the part, or of an axis system (an Axis System feature
or a part of one; x is then meridian 0). Cylinder is a `surface_patch` of a
`Surface::Cylinder` over a full turn and the two lengths (Mirrored extent).

**Spline and Helix** (`gsd_curve.rs`) are wires of cubic B-splines
(`BsplineCurve::interpolate`).

- Spline: points in order, optional tangent directions at the ends and at inner
  points (the cubic pieces between those points are joined tangent with
  `join_chain`), Close Spline (periodic).
- Helix: starting point, axis line, clockwise, starting angle, taper with
  Inward; Height and Pitch, Pitch and Revolution or Height and Revolution; an S
  type pitch law (a smooth step from the pitch to an end pitch, the turn angle
  integrated by Simpson's rule). 48 interpolation points a turn, with exact end
  tangents.

**Parallel Curve** on a plane or planar face (kernel
`curve_offset::parallel_in_plane`): lines stay lines, arcs stay arcs, other
curves become cubics through 96 offset points. Outside corners are rounded by an
arc of the distance, inside corners trimmed to the crossing. On a curved face
every point is moved across the face square to the curve by a discrete geodesic
march (64 steps, each laid back on the surface and turned into its tangent
plane), stopped at the distance along the face (Geodesic) or where the chord
reaches it (Euclidean). It takes a tangent-continuous curve.

The dialog defaults of Sphere and Cylinder (radius 20, parallels ±45°,
meridians ±135°, cylinder length 20) have not been checked.

Where the other tools are described:

| Tools | Note |
|---|---|
| Extrude, Revolve | [surface-extrude-revolve.md](surface-extrude-revolve.md) |
| Options of the curve, surface and operation tools, Network, Corner, Deform, patterns | [surface-options.md](surface-options.md) |
| Depth of Multi-sections Surface, Fill, Sweep, Healing, Connect | [gsd-depth.md](gsd-depth.md) |
| Join | [join.md](join.md) |
| Offset, Extrapolate, Blend | [gsd-offset-extrapolate-blend.md](gsd-offset-extrapolate-blend.md) |
| Split, Trim | [cutting-tools.md](cutting-tools.md) |
| Curve Smooth | [curve-smooth.md](curve-smooth.md) |
| Curve from Table | [table-curve.md](table-curve.md) |

## 3. Rules that hold throughout

- A sheet is a body like a solid in the tree and in naming; its features live in
  Geometrical Sets, never in a Part Body.
- Every surface command follows the dialog rule of the project: it opens with
  its selection boxes, an empty selection is never an error.
- Kernel operations on sheets return results that pass the sheet checker, as
  solid operations pass `check_solid`.

## 4. Swept and filled surfaces

Sweep, Multi-sections Surface and Fill (`gsd_surface.rs` in the model and the
kernel; one dialog type in `commands/gsd_surface.rs`, module `gsd_surfaces`).
This section is their base; the further options are in
[gsd-depth.md](gsd-depth.md). Every input is a curve (a wire result, an edge, a
sketch, a sketch element); the pieces of a box are chained end to end in any
order (`gsd_surface::chain`). The sheets are built on the skin and the Coons
patch of `bspline::skin` by `grid_sheet`, which shares the edges between
neighbouring patches and cuts a skin closed around its sections at its coupling
rows (in two at least).

- **Explicit sweep:** the profile, as placed, is carried along the guide by the
  guide's rotation-minimizing frame (double reflection), at 12 stations a guide
  curve at first, doubled until the sections halfway between them lie on the
  skin within 0.001 mm (`gsd_surface/stations.rs`). There is one skin per guide
  curve. A closed guide spreads the twist of the turn so the sheet closes. A
  spine keeps the profile planes square to the spine at the point nearest each
  guide station. A closed profile with corners gives a face for each of its
  curves, a smooth one two faces. Sweeps of files from before `by_curve` keep two
  faces over the corners, so that what was built on them finds its faces.
- **Line sweep:** Two limits is the ruled skin of degree 1 between two guides,
  vertex coupled when both have as many pieces.
- **Circle sweeps:** Three guides gives 24 arcs through the guides' points at
  the same length ratio. Center and radius is a pipe by the same frames, leaving
  its end circles square to them, so that the ends stay flat when it is offset
  or thickened.
- Guides of the frame-carried sweeps must be tangent continuous.
- **Multi-sections Surface:** the skin through the sections with Ratio, Tangency
  (Tangency then curvature is the same) or Vertices coupling. Open sections
  start near the previous start; closed ones at the vertex nearest the previous
  closing point (or the one given) and turn the way the previous one turns (area
  vectors), with Reverse direction per section.
- **Guides of a multi-sections surface** are met by correcting the skin, not by
  a Gordon surface: each guide is found where it crosses every section
  (golden-section search on the guide against the section's iso curve; a guide
  that misses one is refused), and at 6 stations between two sections the skin
  is moved by the gap at every guide, spread across the section between the
  guides. The moved surface is fitted through its points per coupling column over
  common parameters, so neighbouring columns share their edges and section
  corners stay corners.
- **Tangent supports at the end sections:** the skin's own direction off the
  section, per control column, is laid into the support's tangent plane (exact on
  a plane, to the control polygon on a curved support).
- **Fill:** a planar closed boundary gives a planar face. The other boundaries,
  the supports and passing points are described in
  [gsd-depth.md](gsd-depth.md) §2 and
  [surface-fitting.md](surface-fitting.md) §4.
