# Design note: the geometry kernel (data model, analytic geometry, checking)

- Intersections: [intersections.md](intersections.md). Booleans:
  [booleans.md](booleans.md).
- Code: `crates/kangal-geom` (curves, surfaces, bodies, intersection, booleans,
  measuring, tessellation) and `crates/kangal-kernel` (the operations on top of it:
  revolved and lofted bodies, fillets, shells, sheets ...). `kangal_kernel` passes the
  modules of `kangal_geom` on.
- **Rule:** a kernel operation returns a solid that passes `check_solid`, or an
  error. Never a "mostly right" solid.

## 1. Overview

| Module | Content |
|--------|---------|
| `tol.rs` | The tolerances (§4) |
| `geom.rs` | `Plane`, `Frame`, `Ray`, `Mesh` (+ `volume`, `area`) |
| `curve.rs` | `Line`, `Circle`, `Ellipse`, `Curve`: evaluation, derivatives, projection |
| `surface.rs` | `Cylinder`, `Cone`, `Sphere`, `Torus`, `Surface` (with `Plane`): evaluation, derivatives, normal, projection, domain, poles |
| `brep.rs` | Topology: `Solid`, `Lump`, `Shell`, `Face`, `CoEdge`, `Edge`, vertices |
| `uv.rs` | Edge sampling; face loops in the parameter plane (seams and poles) |
| `check.rs` | `check_solid` and `Defect` |
| `primitive.rs` | `make_box`, `make_cylinder`, `make_cone`, `make_sphere`, `make_torus` |
| `prism.rs` | Prism from sketch regions (Pad) |
| `kangal-kernel/src/revolve.rs` | Revolution of sketch regions about an axis in their plane (Shaft / Groove; [revolve.md](revolve.md)) |
| `tess.rs`, `trim.rs` | Tessellation: planar faces, structured grids, trimmed curved faces |
| `profile.rs`, `bvh.rs` | 2D profiles (chains of lines and arcs, circles; see [sketch-arcs.md](sketch-arcs.md) §3) and triangulation; picking acceleration |
| `intersect/` | Curve / surface, curve / curve, surface / surface intersections ([intersections.md](intersections.md)) |
| `boolean/` | `unite`, `subtract`, `intersect` with history; `check_solid_deep` ([booleans.md](booleans.md)) |

Everything is written from textbook geometry. The crates build for
`wasm32-unknown-unknown`.

## 2. Data model

```text
Solid ── lumps ──► Lump { shells: [outer, void, void, ...] }
  │                         │ ShellId
  │                         ▼
  ├── shells ──► Shell { faces: [FaceId] }          (connected, closed)
  │                         │
  ├── faces ───► Face { surface: Surface,           (see §3)
  │                     reversed: bool,             outward normal = ± surface normal
  │                     loops: [outer, hole, ...] } each loop: Vec<CoEdge>
  │                                                    │
  │                                                    ▼
  │                                     CoEdge { edge: EdgeId, reversed: bool }
  │                                                    │
  ├── edges ───► Edge { curve: Curve, t0, t1,  ◄───────┘
  │                     start: VertexId, end: VertexId, seam: bool }
  └── vertices ► DVec3
```

- A **solid** is a set of **lumps** (disjoint pieces of material). A lump has an
  outer shell and any number of void shells. Several lumps are allowed: a pad
  of several separate regions is one solid with several lumps, and booleans
  can split a body into pieces.
- A **shell** is a connected, closed, orientable set of faces.
- A **face** lies on one surface and is bounded by loops; the first loop is the
  outer boundary. `reversed` says that the outward normal (out of the
  material) is the opposite of the surface normal. This lets faces share
  surfaces (and keeps the surface definition canonical: a hole's cylinder is
  the same `Cylinder` as a boss's, used reversed).
- A **co-edge** is the use of an edge by a loop, along or against the edge.
- An **edge** runs along its curve from parameter `t0` (vertex `start`) to `t1`
  (vertex `end`), `t0 < t1`. A closed edge (a full circle) has
  `start == end` and `t1 − t0 = 2π`. Edges know their parameter range so they
  can be evaluated, split and intersected without guessing; for lines `t` is
  arc length.
- **Vertices** are points.

### Orientation conventions

- Seen from outside (outward normal towards the viewer), **the material of a
  face is on the left of every co-edge**: the outer loop runs counter-clockwise,
  holes clockwise.
- Hence every edge of a closed shell is used exactly twice, once in each
  direction (the two faces see it from opposite sides).
- Outer shells have positive signed volume, voids negative.
- In the parameter plane of a face that is not reversed, the outer loop is
  counter-clockwise (because the surface normal is `∂P/∂u × ∂P/∂v`); for a
  reversed face it is clockwise.

## 3. Analytic geometry

All parametrisations are in a right-handed orthonormal `Frame (O; X, Y, Z)`,
with `e(u) = cos u·X + sin u·Y`.

Beside the analytic curves and surfaces below, `Curve` has `Intersection` (a marched
curve, [intersections.md](intersections.md) §5), `Spline` and `Bspline`, and `Surface`
has `Extrusion`, `Sweep` and `Bspline` ([bspline.md](bspline.md),
[nurbs-face.md](nurbs-face.md)).

### Curves (`curve.rs`)

| Curve | `P(t)` | Domain |
|-------|--------|--------|
| `Line { origin, dir }` | `origin + t·dir`, `|dir| = 1` | ℝ |
| `Circle { center, x, y, radius }` | `center + r(cos t·x + sin t·y)` | periodic `2π` |
| `Ellipse { center, x, y, a, b }` | `center + a cos t·x + b sin t·y` | periodic `2π` |

Methods: `eval`, `d1`, `d2`, `project` (parameter of the closest point; in
`[0, 2π)` for periodic curves), `closest`, `distance`, `period`,
`project_in(p, t0, t1)` (closest within an edge's range), `validate`.

- Circle projection is `atan2` in the circle's plane; at the centre every point
  is closest and `t = 0` is returned.
- Ellipse projection: the closest point of a planar curve to `p` is the closest
  point to `p`'s projection into its plane. With `a ≥ b` and the point in the
  first quadrant, the closest point is `(a²x₀/(a²+s), b²y₀/(b²+s))`, `s` the
  unique root on `(−b², ∞)` of a strictly decreasing function (Lagrange
  condition), found by bisection; points on the axes are solved in closed form
  (inside the evolute's cusp on the major axis the closest point is off the
  axis). Robust for any eccentricity.

### Surfaces (`surface.rs`)

| Surface | `P(u, v)` | Domain | Poles |
|---------|-----------|--------|-------|
| `Plane { origin, x, y }` | `origin + u·x + v·y` | ℝ² | — |
| `Cylinder { frame, radius }` | `O + r·e(u) + v·Z` | `u` periodic, `v ∈ ℝ` | — |
| `Cone { frame, radius, half_angle }` | `O + (r + v tan α)·e(u) + v·Z` | `u` periodic; `v` on the nappe where the radius ≥ 0 | apex `v = −r / tan α` |
| `Sphere { frame, radius }` | `O + r(cos v·e(u) + sin v·Z)` | `u` periodic, `v ∈ [−π/2, π/2]` | `v = ±π/2` |
| `Torus { frame, major R, minor r }` | `O + (R + r cos v)·e(u) + r sin v·Z` | both periodic | — |

- `v` of a cylinder and cone is the **height along the axis**; the cone's
  `half_angle` is in `(−π/2, π/2)` without 0 (negative: the radius shrinks
  with `v`). A cone with `radius = 0` has its apex at the origin.
- **Normal:** `∂P/∂u × ∂P/∂v` normalised, evaluated in closed form, so it is
  defined at the poles (sphere poles: `±Z`; the cone apex: depends on `u`). It
  points away from the axis, the centre, or the tube's centre circle.
- Methods: `eval`, `d1` (`[Pu, Pv]`), `d2` (`[Puu, Puv, Pvv]`), `normal`,
  `project` (parameters of the closest point; angles in `[0, 2π)`), `closest`,
  `distance`, `domain`, `poles`, `pole_at`, `validate`.
- **Projection:** cylinder, sphere: `atan2` and height / latitude. Cone: the
  closest point lies on the generator in the half-plane through `p` (the
  opposite generator is never closer), clamped at the apex. Torus: in the
  meridian half-plane through `p` the closest point is on that half-plane's
  tube circle (true because `R > r`). Where the closest point is not unique
  (on the axis, at a centre) a deterministic one is returned (`u = 0`,
  `v = 0`).
- **Special places:** sphere poles and the cone apex are poles: `u` is
  undefined there; projection returns `u = 0`, round-trip tests compare points
  instead of `u`. **Tori must be ring tori, `R > r`** (with tolerance):
  horn (`R = r`) and spindle (`R < r`) tori are rejected by `validate` and by
  `make_torus` — they self-intersect and their projection is not unique.
  The parametrisations are **orthogonal** (`Pu · Pv = 0`) everywhere, which
  the tessellator uses for its metric.

## 4. Tolerances (`tol.rs`)

**One global modelling tolerance**, not per-entity tolerances:

| Constant | Value | Meaning |
|----------|-------|---------|
| `tol::LINEAR` | 1e-6 (mm) | Two points closer are the same point. Vertices lie on their edges' curves, edges on their faces' surfaces within it; no edge is shorter; radii must exceed it. |
| `tol::PARAM` | 1e-9 | Unit vectors and orthogonal frames; parameter equality; non-empty parameter ranges. |
| `tol::CLOSE` | 1e-6 | A loop closes in the parameter plane (a failure is off by a whole period). |
| `tol::ANGULAR` | 1e-9 (rad) | Parallel directions: axes, normals. |
| `tol::MODEL_SIZE` | 1e6 (mm) | The model space; unbounded lines are intersected inside it. |

Why global: the analytic elements are exact up to rounding (≈1e-12 relative), and
fitted ones are held to the same tolerance. One tolerance far above rounding and far
below anything a user models keeps all tests and operations consistent, and nothing
has to propagate tolerances.

**The one exception is an edge of an import** (`Edge::gap`, mm). A file
promises its shape to an accuracy of its own, often 0.01 mm, and its faces
are not to be changed; where they do not meet, the edge says how far it may
lie off them and off its vertices. `Edge::reach` is the larger of the gap
and `LINEAR`, and `check_solid` measures that edge by it. The gap is 0 for
every edge the kernel makes, and nothing is different for a body without
one. Copies and pieces of an edge keep it, an edge joined of two takes the
larger, scaling scales it. Triangles are not touched by it: both faces share
the samples of the edge. Booleans, splits, sections, offsets of solids and
shells work with gaps (booleans.md §18, shell.md §1.6) and refuse where a
gap leaves the answer open. An edge cut across or moved with its faces gets a
gap of its own, measured. Such an edge may stop a thousandth beside its
vertex. Its samples within twice the gap of a corner are left out
(`Edge::lost_at`): the way from the last sample to the vertex would otherwise
double back over the next edge, and a sound face would look crossed. A line
that really crosses does so farther in and is refused. Fillets,
chamfers and drafts do not know gaps:
near such an edge they may refuse.

The sketch tolerance (`SKETCH_TOL` in `kangal-model`) is the same 1e-6.

## 5. Seams, poles and the parameter plane (`uv.rs`)

- A face on a periodic surface that wraps around (a cylinder's side, a sphere,
  a torus) has a **seam edge** (`seam: true`) used **twice by that face**, once
  in each direction. Seams are ordinary edges on iso-parameter lines
  (`u = 0`, and `v = 0` on a torus); they are not drawn.
- A face that reaches a **pole** (sphere pole, cone apex) has a **vertex
  there**. There are no degenerate (zero-length) edges: a full sphere is two
  pole vertices, one half-meridian seam edge, one face with the loop
  `[seam, seam reversed]`.
- No edge passes through a pole between its ends (it must be split there).
- Consequence (the invariant the checker and the tessellator rely on):
  **every loop is a closed polygon in the unwrapped parameter plane.**

Mapping a loop: its edges are sampled (§6), projected to `(u, v)`, and
periodic parameters are **unwrapped** along the loop (each taken modulo the
period nearest to the previous one). A seam then lands on both sides of the
domain by itself, because the loop arrives at it from the left or from the
right. At a pole `u` is undefined: the loop gets two points `(u_in, v_pole)`
and `(u_out, v_pole)` joined along the pole line; the direction follows from
"material on the left": for a face that is not reversed the loop walks the
pole line towards `+u` at a pole at the low end of `v`, towards `−u` at the
high end (opposite for reversed faces), by more than 0 and at most one period.
A loop that winds around a periodic direction without a seam (or around a
pole without reaching it) does not close: `UvError::NotClosed`.

**Edges that lie close** (`close_edges.rs`). A pipe on the end of another body
may touch that end's rim from inside, or stand a tenth of a micrometre beside
it; a tube may be a hair wider than the one it goes on. The crescent or ring
between the circles is a sound face, but the circles lie closer than the chords
their samples make of them: the polygons would cross and `check_solid` would say
`LoopsCross`. Where a sample of one edge of a face is beside a chord of another,
but not as it is beside the curve, the other edge gets a sample at the point of
it nearest there. The chords then bulge alike and stand apart as the curves do.
No limit of the check is changed, and an edge that was sampled well gets no
point. The same holds for the charts and the face walk of the booleans
(`EdgePoints::apart`). A point well inside such a face is taken between a sample
and the boundary across from it (`FaceChart::interior`): the middle of the
polygons may lie outside the curves.

## 6. Tessellation (`tess.rs`, `trim.rs`)

Every edge is sampled **once** (`uv::sample_edge`): lines by their two ends,
circles and ellipses with `segments` points per full turn (default
`CIRCLE_SEGMENTS = 64`), the first and last samples being exactly the vertex
positions. Both faces of an edge use exactly these points, so **meshes of valid
closed solids are watertight** (every mesh edge used once in each direction,
tested by welding bitwise-equal points). `Mesh::tris[i].face` is the B-rep
face, `Mesh::edges` / `edge_of` the segments of every non-seam edge.

Faces are triangulated in one of three ways:

1. **Planes:** loops projected into the plane, triangulated with holes (ear
   clipping with hole bridges).
2. **Iso-parametric rectangles:** the face's single loop is the boundary of a
   `u`/`v` rectangle in the parameter plane, possibly with pole sides (every
   face of the primitives and of prisms). A structured grid whose lines go
   through the boundary samples: the boundary nodes *are* the edge samples.
   Opposite sides must be sampled alike, otherwise path 3 is used.
3. **Trimmed faces on curved surfaces** (`trim.rs`), for what booleans
   produce: constrained Delaunay triangulation of the loop points in a plane
   **chart without singular points** — cylinders and tori: the parameter
   plane scaled by the surface metric (the straight direction of cylinders
   compressed, so triangles run along the rulings); cones: their development
   (an isometry; the apex is one ordinary point); spheres: a stereographic
   projection from a point off the face of the face boundary without its
   seams (conformal and circle-preserving: Delaunay in the plane is Delaunay
   on the sphere; poles and seams play no role) — interior grid points on
   spheres and tori, refinement by splitting interior edges until every
   triangle is within the chord tolerance (deviation along the normal ≤
   twice the sagitta of one segment) and does not tilt from the surface
   normal, Lawson flips after every insertion; loop segments are constraints
   and are never flipped or split.
   **Free-form faces bend differently from place to place:** the tolerance
   follows the tightest radius of the face, so a wing with a 2 mm leading
   edge would have its flat sides cut as finely as that edge (a propeller blade:
   400 000 triangles, 10 s). `trim/local.rs` lets a larger gap through where
   the normal turns by no more than about a segment along the edge, up to
   1/2000 of the face's size across: 5 to 16 times fewer triangles.
   **Seams of free-form faces** (`trim/seams.rs`): the samples of a seam are
   projected one by one and come back a rounding apart across it, so three in
   a row can make a triangle without width. A run of samples that keeps one
   parameter within the tolerance is put on one parameter line first; the
   points in space stay.
   **Why the charts:** in the parameter plane a pole is a
   segment and `u` is arbitrary there; a triangle can be counter-clockwise in
   the parameter plane and folded in space, and refinement only made thinner
   folded slivers (a sphere face through both poles with a notch across its
   seam: 60 000 triangles, mesh volume 1 % off; test
   `pole_faces_with_a_notch_across_the_seam`). The projection point of a
   sphere is chosen among the frame's axes and diagonals, the rings' centre
   directions and their antipodes, and points just off the rings on the side
   without material, with the largest clearance from the boundary; it is off
   the face exactly when the rings' signed areas in the chart add up
   positive (the material is bounded). If none qualifies (never seen), the
   parameter plane is used with the fan around a pole rebuilt in space.

**Cache.** `face_triangles` keeps the triangles of the faces it made
in a process-wide cache keyed by a 128-bit digest of everything it reads for
a face: the surface, its side, the loops' sample points and the segment count
(for a sphere also the loops' edges and vertices, which chain its seamless
rings). A solid is triangulated again and again while it is built (the
orientation check of every operation's input and result, the boolean inputs,
the assembly, the deep check, the display), mostly with unchanged faces; the
free-form faces of a part cost tens of milliseconds each. The cache holds
about a million triangles and is emptied when full. Results are the same as
without it (a face with the same digest triangulates the same).

**Accuracy (tested):** for paths 1–2 the mesh volume and area of every
primitive are within a relative `2·k·(1 − cos(π/n))` of the closed form (`k` =
number of curved directions; 0.24 % per direction at n = 64); for path 3 the
volume differs by at most `area × 2R(1 − cos(π/n))` and the area by
`8(1 − cos(π/n))` relative. Both converge as `n` grows (tests at 64 and 256).

**Supported:** any face whose loops are valid by `check_solid` (outer loop and
any number of holes, seams, poles) on any of the five surfaces.
**Not supported / limits:**
- Path 3 is display quality: triangles of three consecutive boundary samples
  (a sagitta thin) can tilt away from the surface normal; their area is
  negligible.
- If constrained Delaunay cannot recover a loop segment (only for loops that
  self-intersect in the parameter plane, which `check_solid` rejects), plain
  ear clipping is used and the mesh may be coarser.
- Refinement stops at 200 000 triangles per face or 16 passes. Where a distance is
  asked for (the meshes for the screen, of machining) it goes on until all triangles
  keep it, 100 passes at the most, and a face that reaches the 200 000 is made again
  with a larger distance: what was left over reached across the face.
- Ellipses are sampled uniformly in their parameter, not by curvature (very
  eccentric ellipses are sampled coarsely near their ends).
- No adaptive sampling by view distance; one `segments` value for all.

### Extents (`extents.rs`)

The box of a mesh is short of anything round: chords cut the round off (an arc
12 high comes out 11.98 high). It is for the camera and for quick looks. What a
person or a script reads as a size, and every box that has to hold the body,
comes from `extents::extents(solid)`; `along(solid, dirs)` gives the reach along
any directions, `face_extents` and `faces_along` that of single faces.

Along a direction a body is farthest at a vertex, at a place of an edge that
runs square to it, or inside a face square to it. The last needs a face that
bulges: planes, cylinders, cones and extrusions are skipped, since a straight
line of the surface leads from each point to the boundary. Circles, ellipses,
spheres and tori are in closed form. Other curves are looked at between their
knots and each top followed by a golden section. Of a B-spline face only the
pieces whose control points reach farther than what is known are looked at, the
farthest first, and each top followed by Newton's steps: to a thousandth of the
modelling tolerance. A place inside a face counts only where the face is
(`FaceChart`), and, where the outline in the parameters does not have it, only
beside the inner part of an edge: the surface goes on past the end of a narrow
face, between the lines of its two sides. `Extents::exact` tells the closed form from the search. The box
of a whole body is kept by its content, so reading it again costs a digest.

## 7. Primitives (`primitive.rs`)

| Primitive | Placement | V | E | F | Seams and poles |
|-----------|-----------|---|---|---|-----------------|
| `make_box(frame, dx, dy, dz)` | `[0,dx]×[0,dy]×[0,dz]` | 8 | 12 | 6 | — |
| `make_cylinder(frame, r, h)` | axis `Z`, `z ∈ [0, h]` | 2 | 3 | 3 | seam line at `+X` |
| `make_cone(frame, r0, r1, h)`, both > 0 | truncated | 2 | 3 | 3 | seam line |
| `make_cone` with `r0` or `r1` = 0 | apex | 2 | 2 | 2 | seam from the base circle to the apex vertex |
| `make_sphere(frame, r)` | centre `O` | 2 | 1 | 1 | half-meridian seam between the pole vertices |
| `make_torus(frame, R, r)` | centre `O`, `R > r` | 1 | 2 | 1 | meridian (`u = 0`) and outer parallel (`v = 0`) seams through one vertex |

Errors (`PrimitiveError`), never solids, for: NaN / infinite dimensions, a
frame that is not orthonormal, dimensions not larger than `tol::LINEAR`, cone
radii that are neither 0 nor larger than the tolerance, equal cone radii (a
cylinder), `R ≤ r` for a torus. Box and cylinder are built by `prism`.

## 8. The validity checker (`check.rs`)

`check_solid(&Solid) -> Result<(), Vec<Defect>>`. Stages; a stage runs only
when the earlier ones found nothing (so one broken index does not produce
hundreds of geometric reports). Every `Defect` names the entity.

1. **References and numbers:** `Empty`, `NotFinite`, `BadReference` (indices,
   empty loops / shells / lumps, faces without loops), `BadGeometry` (curve /
   surface definitions: unit axes, orthonormal frames, radii, ring torus,
   proper cone).
2. **Topology:** `BadRange` (`t0 < t1`, at most one period, closed range ⇔
   closed edge), `EdgeUse` (every edge used exactly once forward and once
   reversed: closed and manifold along edges), `SeamFlag` (seam ⇔ both uses in
   one face), `OpenLoop` (end of each co-edge = start of the next),
   `FaceShells`, `ShellLumps`, `ShellDisconnected`, `EdgeAcrossShells`,
   `UnusedVertex`, `NonManifoldVertex` (the faces around a vertex form one
   fan), `Euler` (per shell `V − E + F − (L − F) = 2 − 2g` with `g ≥ 0`: even
   and ≤ 2).
3. **Geometry of the topology:** `VertexOffCurve` (edge ends at its vertices),
   `DegenerateEdge` (length ≤ tolerance), `EdgeOffSurface` (16 samples per edge
   on every face using it), `EdgeThroughPole`.
4. **Parameter plane:** `LoopParameters` (loop not closed in the parameter
   plane, §5), `LoopOrientation` (outer loop counter-clockwise, holes
   clockwise, relative to the outward normal), `InnerLoopOutside`,
   `LoopsCross` (proper crossings between any two loop segments of a face),
   `ZeroAreaFace`.
5. **Orientation in space:** `ShellOrientation` (signed volume of the
   tessellated shell positive for outer shells, negative for voids — normals
   point out of the material), `VoidOutside` (bounding boxes).

Not checked by `check_solid`: self-intersection of the surface of a shell
(faces of one shell crossing each other away from shared edges), lumps
overlapping each other, voids touching their outer shell; containment of
voids beyond bounding boxes. The optional, much more expensive
`check_solid_deep` ([booleans.md](booleans.md) §9) checks these with
the intersection machinery (sampling-based), for tests and debugging.

Holes of faces on periodic surfaces are shifted by whole periods into the
window of their outer loop before the parameter-plane checks and the
tessellation (`uv::align_holes`): loops are mapped independently, and
a hole of a sphere face can land one period away from its outer loop.

Tests (`check.rs`, `prism.rs`, `primitive.rs`, `tess.rs`): every primitive
and prism passes (including holes, islands and several regions, and 25 random
placements per primitive); broken solids fail with the right defect: a missing
face, a flipped face, an edge used once, a vertex off its curve, an edge off
its surface, wrong loop orientation (such as circle holes that run like outer circles), a wrong
seam flag, a periodic face without a seam, solids touching at a vertex, a
disconnected shell, inside-out solids, wrong or misplaced voids, NaN, bad
references, open loops.
