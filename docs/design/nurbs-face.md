# Design note: the general NURBS face

`Surface::Bspline` is a first-class face kind of the kernel. It evaluates, projects,
tessellates, intersects, takes part in booleans, transforms and measures. It has no
command of its own: lofts, Multi-sections Solid, Rib and Slot along a 3D spine and the
surface tools ([surfaces.md](surfaces.md)) build on it.

Code: `crates/kangal-geom/src/bspline/surf.rs` (the surface), the `Bspline` arms across the
kernel, and tests in `crates/kangal-geom/src/bspline/tests_surf.rs`,
`crates/kangal-geom/src/intersect/tests_nurbs.rs`,
`crates/kangal-kernel/src/base_tests/boolean_nurbs.rs` and
`crates/kangal-geom/src/measure/tests.rs`.

**Rule:** an operation on a free-form face returns a solid that passes `check_solid`, or
a clean error naming what is not supported. It never returns a broken solid.

## 1. Representation

`Surface::Bspline(Arc<BsplineSurface>)` is a rational tensor-product
B-spline:

- Degrees `[p, q]`, a knot vector and a control-point count per direction.
- Control points are stored row by row (`P_ij` at `i·count_v + j`, with
  `i` along `u`). Weights are optional; `None` means non-rational.
- Each direction is either clamped or periodic. In a periodic direction
  the last `p` rows repeat the first `p` and the knot spacing repeats.
  `BsplineSurface::new_periodic` checks this and refuses a net that does
  not repeat.
- The parameter domain is the knot range `[k_p, k_n]` in each direction.
  `Surface::domain` reports the period of periodic directions, so the
  rest of the kernel treats them like the `u` of a cylinder: seams,
  `period_shift` and unwrapping in the chart all work unchanged.
- A cache built once holds derived values:
  - the extension per direction;
  - the speed bounds (`speed_bounds`), as bounds on `|S_u|` and `|S_v|`;
  - `min_radius`, a lower bound on the radius of curvature, as `0.5 / κ_max`
    sampled, floored at `10·tol::LINEAR`;
  - the control-net bounding box.

**Extension.** A clamped direction of a non-rational surface continues its
end polynomials past the domain by `EXTENSION = 0.2` of the domain's
length. Evaluation and projection accept such parameters. As a result, an
intersection curve traced up to a face boundary that lies on the patch
boundary still runs on a smooth surface. Rational surfaces and periodic
directions get no extension. Faces always lie inside the domain itself.
The extension is shorter where the continued surface would come to rest and
turn back over itself (`bspline/surf/past.rs`): spans a hundredth of the
length each beside the blunt end of a wing do so a tenth of a millimetre past
it. The continuation then lay a few ten-thousandths off the skin with its
normal the other way, so that rays missed the skin and no cut through the body
was trusted. The search for the closest point still runs through all of the
extension, since places in it lead to feet on the surface beside a sharp edge;
a foot on the part that runs back is searched once more on the surface itself.

## 2. Evaluation and operations

- `ders2` evaluates the point and its first and second derivatives with
  the rational quotient rule. `d1`, `d2`, `normal` and `curvatures`
  (principal curvatures from the first and second fundamental forms) build
  on it. Finite differences confirm them in the tests.
- `project(p)` works in three steps:
  1. Seeds come from a grid of at most `MAX_SEEDS` points (more where the
     knot spans are dense).
  2. Newton iteration on `(S − p)·S_u = (S − p)·S_v = 0` runs from the best
     seeds, clamped to the domain (or its extension) and wrapped in
     periodic directions.
  3. The closest result wins.

  This is the inversion used by `Surface::project`; it is exact to rounding
  for points on the surface.
- Other operations:
  - `bbox`: the control net's box. The convex hull property makes it valid.
  - Shape: `insert_knot` (Boehm, either direction), `split(dir, t)`,
    `sub_patch(u, v)`, `reversed(dir)`, `transposed` (swaps `u` and `v`;
    the normal flips), `reversed_param`.
  - Iso curves: `iso(dir, t)` gives an exact `BsplineCurve`, rational if
    the surface is. Faces built on a patch use them as edges
    (`Curve::Bspline`).
  - Transforms: `map(f, flip)` moves the control points, which is exact
    for affine maps. `transformed` applies a rigid transform. Mirrors flip
    `v`, and `transform::map_uv` maps parameters to match.

## 3. Tessellation

A free-form face gets a structured grid only when it is a whole patch (below).
Otherwise `trim::triangulate_face` triangulates its trimmed loops in the
parameter plane:

- `bspline_grid` adds Steiner points: every knot span is cut into rings
  and segments chosen by the requested density, so curved spans get more
  points.
- Refinement then splits triangles whose chord error is above the
  tolerance taken from `min_radius` (`chord_tolerance`). The angular
  tolerance is the same as for analytic faces.
- The refinement measures lengths in a metric squashed per parameter
  direction (`trim::squash`): the largest normal curvature along each
  direction, sampled over the face, relative to the sharper one. A thin
  tube swept along a long, gently bent spline (a pipe of radius 2 along
  400 mm) bends sharply around and hardly along; with one isotropic
  metric its triangles were as short along the tube as around it, about
  130k per face. Squashed, the triangles run long along the tube within
  the same chord tolerance (about 35k for the whole closed pipe). The
  refinement also splits the interior edge whose own midpoint is farthest
  off the surface, not only the longest one.
- Edges are sampled once and shared by both faces (the edge-sampling rule
  of the tessellator), so a closed solid of free-form faces is watertight.
  Seams of periodic faces are handled like those of cylinders.

**Whole patches** (`trim/patch.rs`). A face with one loop that runs along the
four sides of a rectangle of its parameters, none of them a point, is a grid:
the tubes of a pipe, lofts, the sides of blades.

- Each direction is cut at the knots, halved until the surface lies within the
  tolerance of the chords at 17 places across, then as many lines are taken
  out again as the tolerance allows. The quarters of the last halves are among
  the lines to choose from: of halves alone up to twice as many would stay in
  each direction. A direction gets half of the tolerance.
- The middle of every cell is judged by the same rule as a triangle of the
  refinement, and must not lean away from the normal. Coarse cells get lines of
  their own, four rounds at most.
- The samples of the sides stay as they are, so the neighbours fit; a strip of
  triangles joins them to the first line inside.
- Whatever does not fit this goes to the refinement.

The tests check watertightness, volume convergence (1e-3 at 128 segments)
and that mesh vertices lie on the surface.

Known point: the mesh's area overestimates a doubly curved face by about
5e-4 at 256 segments, because thin triangles from the constrained
triangulation zig-zag. Volume and display are not affected.

## 4. Intersections

**Surface/surface.** Free-form pairs go through the general path
(`intersect/ssi_general.rs`): subdivision to seed points, then the
marcher (`marched.rs`).

- **Subdivision.** The B-spline surface always ranks first, so it is cut
  before the other surface.
  - A patch's bound is `rad = s_u·h_u + s_v·h_v`, from the speed bounds and
    the patch size.
  - Its normal cone is `min(rad / min_radius, π)`.
  - Iso curves used to cut are exact `Curve::Bspline`.
- **Signed distance.** For a patch, `implicit::signed_distance` is the
  distance to the patch, signed by the side of the normal. Past an edge it
  is the distance to that edge. This keeps the marcher and the seed filter
  from following the clamped continuation of the surface far from the
  patch.
- **Marcher.**
  - A branch stops when it leaves the domain grown by half the extension
    (`on_patch`).
  - A branch that stalls at the patch limit ends there (`past_patch`),
    exactly on the edge: the point of the boundary iso-curve on the other
    surface is solved (`edge_point`), not left a few smallest steps short.
    The same holds for a branch cut at the edge between two steps, and a
    seed within the modelling tolerance of the edge is moved onto it.
  - Seeds that are not on the patch are dropped.
- Which surfaces go this way:
  - NURBS × plane, cylinder, cone, sphere, torus and NURBS all take this
    path.
  - `coaxial()` refuses free-form surfaces up front, so no NURBS is
    mistaken for a surface of revolution.
  - The extrusion shortcut (`ssi_extrusion.rs`) does not apply; an
    extrusion against a NURBS goes the general way.
- **Coincidence.** Two B-spline surfaces are `Same` when they are the same
  `Arc` or equal. They are `Opposite` when one equals the other `reversed`
  in either direction or `transposed`.
- **Fitted curves.** `bspline::intersect_surfaces` (trace and fit) also
  accepts free-form surfaces and returns NURBS curves with pcurves on both.

**Curve/surface and curve/curve.** These involve a free-form surface or a
3D B-spline curve:

- They are found by dense sampling followed by Newton refinement
  (`sampled_contacts`).
  - A line is first clipped to the control-net box.
  - The sample count comes from `min_radius` of both sides.
- Hits whose distance to the surface exceeds `10·tol::LINEAR` are dropped.
  These are jumps across a patch edge.
- The local-minimum threshold of the curve/curve sampler grows with the
  sample spacing.
- B-spline curves on the same carrier, or on a reversed copy, give an
  overlap.

Tests check:

- that every curve point lies on both surfaces (within `10·tol::LINEAR`);
- that every sign change of the distance seen on a 60 × 60 grid lies near
  a curve;
- that every sign change along 24 random lines is a hit.

## 5. Booleans

The boolean pipeline (imprint, split, classify, assemble) needs nothing
specific to free-form faces beyond the intersections, the chart and the
tessellation above.

Tests, each checked with `check_solid`, `check_solid_deep`, a watertight
mesh and the exact volume within 2e-3:

- A box minus the free-form-topped block, the block minus the box, and
  their common part. The volume under the top is the exact integral of
  the Bézier sub-patch.
- The block united with a cylinder through its top and bottom, and the
  block minus the cylinder. The common volume comes from polar Gauss
  quadrature of the top over the disk.

## 6. Measure

`measure` integrates a free-form face like a swept one:

- **Method.** It is a loop integral in `v` of the `u`-antiderivative, with
  the antiderivative computed by Gauss–Legendre quadrature. There are two
  pieces per knot span in `u`, repeated over every period a periodic
  direction spans (`bspline_breaks`).
- **Exactness.** Results are marked numeric (`exact = false`). They are
  refined by halving until two passes agree to `NUMERIC_TOLERANCE`.
- **Tested values.**
  - The sample block's volume agrees with its exact value to 1e-7.
  - Its centroid in `x` and `y` agrees with the Bernstein moments to 1e-6.
  - Its area agrees with the planar sides plus a direct 400 × 400
    quadrature of the top to 1e-6.
  - A periodic tube's volume agrees with the section area times the
    height.

## 7. Tolerances

No new literal tolerances in operation code:

- Distances come from `tol::LINEAR`: hit acceptance `10·LINEAR`, the
  `min_radius` floor `10·LINEAR`, and the curve/curve threshold
  `1e3·LINEAR + spacing`.
- Parameters come from `tol::PARAM`, scaled by the domain length:
  `contains`, `within` and `at_limit`.
- Tessellation chords use `min_radius`.
- Measure uses `NUMERIC_TOLERANCE`.

## 8. Around the face

- **Offset.** `shell::offset_surface` fits the offset within 0.1·LINEAR
  ([surface-fitting.md](surface-fitting.md) §5), so Shell and Thickness work on free-form
  faces.
- **Draft.** `draft` refuses a free-form face ("a free-form face has no exact draft").
- **Up to Surface / Up to Plane limits.** These refuse a free-form surface as the limit.
- **Fillet and chamfer.** These are not tested across free-form faces. `coaxial` is
  false for them.
- **Sweep.** The fillet face (`Surface::Sweep`) keeps its own kind; the intersections
  work on its exact NURBS form (`SweepSurface::to_bspline`, made once), so it meets other
  faces like a B-spline face.
- **Coincidence with analytic surfaces.** A B-spline surface lying on a plane is
  coincident with it when all its control points lie on it (exact: the surface lies in
  their hull); one lying on a cylinder when a grid of four points per knot span lies on
  it with radial normals (a sampled test). Oriented by the normals (`Same` / `Opposite`).
  The flat and round sides of a loft between equal sections merge with a block or a
  cylinder placed flush against them.
- **Speed.** A boolean through a doubly curved face takes 1 to 3 s in a debug test
  build, mostly in subdivision and marching. Surface / surface results are cached between
  operations ([intersections.md](intersections.md) §5): the same boolean again (preview,
  then OK) finds its intersections there.

## 9. What features can rely on

- A solid whose faces include `Surface::Bspline` faces is valid input to every boolean
  (unite, subtract, intersect), and the results pass `check_solid_deep`.
- Edges between B-spline faces, and between a B-spline face and an analytic face, can be
  `Curve::Bspline` (exact iso curves) or `Curve::Intersection` (marched). Both
  tessellate watertight.
- Periodic directions work: a closed tube face with a seam edge and planar caps is a
  valid solid that measures and tessellates correctly.
- Transforms, mirrors, patterns and scaling (affine maps of the control net) keep such
  solids exact.
- Measure gives numeric volume, area and centroid.
