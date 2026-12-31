# Design note: analytic intersections

- Code: `crates/kangal-geom/src/intersect/`. Builds on [kernel.md](kernel.md) (§3
  geometry, §4 tolerances, §5 seams and poles).
- **Rule:** every returned point and every sampled point of every returned
  curve lies on both inputs within `tol::LINEAR`; tangency and coincidence are
  classified explicitly; nothing returns NaN or panics on valid input; what
  cannot be decided is `IsectError::Uncertain`, never a silently dropped
  branch.

## 1. Overview

| File | Content |
|------|---------|
| `intersect/mod.rs` | Result types (`Contact`, hits, `Overlap`, `IsectCurve`, `IsectGeom`, `IsectPoint`, `SurfaceSurface`, `Aabb`, `IsectError`) |
| `intersect/poly.rs` | `Poly`; real roots and extrema on an interval by derivative recursion; bisection; golden section |
| `intersect/implicit.rs` | `signed_distance(surface, p)` (exact); the implicit equation restricted to a curve chart |
| `intersect/curve_surface.rs` | `curve_surface`, `curve_surface_in` |
| `intersect/curve_curve.rs` | `curve_curve`, `curve_curve_in`, `min_distance` |
| `intersect/ssi_analytic.rs` | Coincidence and closed forms of surface / surface |
| `intersect/ssi_general.rs` | General surface / surface: subdivision, seeds, tangent points |
| `intersect/marched.rs` | `MarchedCurve`, `refine_point`, the marcher |
| `intersect/surface_surface.rs` | `surface_surface`: dispatch, orientation |
| `intersect/sampled.rs`, `marched_samples.rs` | Sampled contacts; kept points of an edge (§2, §5) |
| `intersect/ssi_extrusion.rs`, `ssi_extrusion_quadric.rs`, `ssi_graph.rs`, `ssi_revolved.rs`, `known_contact.rs` | Special surface pairs and known contacts (§5) |

### Public API

```rust
// Curve / surface (unbounded: lines inside the model space; periodic t in [0, 2π))
fn curve_surface(c: &Curve, s: &Surface) -> Result<CurveSurfaceResult, IsectError>;
fn curve_surface_in(c: &Curve, t0: f64, t1: f64, s: &Surface) -> Result<CurveSurfaceResult, IsectError>;
struct CurveSurfaceResult { hits: Vec<CurveSurfaceHit>, on_surface: Option<[f64; 2]> }
struct CurveSurfaceHit { t, point, uv, contact: Contact, angle, band: [f64; 2] }

// Curve / curve
fn curve_curve(a: &Curve, b: &Curve) -> Result<CurveCurveResult, IsectError>;
fn curve_curve_in(a: &Curve, ra: [f64; 2], b: &Curve, rb: [f64; 2]) -> Result<CurveCurveResult, IsectError>;
fn min_distance(a: &Curve, ra: [f64; 2], b: &Curve, rb: [f64; 2]) -> Result<(f64, f64, f64), IsectError>;
struct CurveCurveResult { hits: Vec<CurveCurveHit>, overlaps: Vec<Overlap> }
struct CurveCurveHit { ta, tb, point, contact, band_a }
struct Overlap { a: [f64; 2], b: [f64; 2], sign: f64, offset: f64 }   // tb = sign·ta + offset

// Surface / surface
fn surface_surface(a: &Surface, b: &Surface, region: &Aabb) -> Result<SurfaceSurface, IsectError>;
enum SurfaceSurface { Coincident(Coincidence /* Same | Opposite */),
                      Curves { curves: Vec<IsectCurve>, points: Vec<IsectPoint> } }
struct IsectCurve { geom: IsectGeom, contact: Contact }
enum IsectGeom { Exact { curve: Curve, range: [f64; 2] }, Marched(Box<MarchedCurve>) }
struct IsectPoint { point, uv_a, uv_b, kind: PointKind /* Isolated | Junction */ }

enum Contact { Transversal, Tangent, Singular }
fn signed_distance(s: &Surface, p: DVec3) -> f64;
fn refine_point(a: &Surface, b: &Surface, x: DVec3, along: Option<DVec3>) -> Option<DVec3>;
```

## 2. Tolerances and conventions

All decisions use `tol.rs` (one place). The two that matter here beside `LINEAR`:

| Constant | Value | Meaning |
|----------|-------|---------|
| `tol::ANGULAR` | 1e-9 rad | Parallel directions (axes, normals). `LINEAR / ANGULAR` = 1 m. |
| `tol::MODEL_SIZE` | 1e6 mm | Model space. Unbounded lines are intersected inside the ball of radius `√3·MODEL_SIZE`; closed forms whose conics exceed it are replaced by the general method (they would be inaccurate in `f64`). |

- **Signed distance.** Each surface has an exact signed distance (positive on
  the normal side): plane `n·(p − o)`, cylinder `ρ − r`, sphere `|p − c| − r`,
  torus `√((ρ − R)² + z²) − r`, cone: distance to the **nappe** (the kernel's
  cone is one nappe; behind the apex the apex is the closest point). All are
  1-Lipschitz in space; every "on the surface" decision is `|d| ≤ LINEAR`.
- **Bands.** A contact of a curve is the maximal parameter interval where the
  curve is within `LINEAR` of the other entity (`band`). Two crossings closer
  than the tolerance are one contact. A tangent contact has a wide band
  (≈ `2√(2·LINEAR/κ)` for curvature `κ`); booleans can use the band ends as
  the extent of the contact.
- **Contact.** By the sign of the distance on both sides of the band:
  opposite → `Transversal` (the curve changes side; a tangential crossing of
  odd order is also `Transversal`, with a wide band and `angle ≈ 0`); same →
  `Tangent`. At a cone apex the normal is undefined: `Singular`.
- **Ends of ranges.** The bounded entry points compute on the whole curve
  (lines: an extended range) and only filter: a contact whose band reaches the
  range is kept, its parameter clamped into the range, and moved exactly onto
  the end when within `LINEAR` of it (no sliver edges). A closed range reports
  a seam contact once (at `t0`).
- **Orientation.** Transversal surface / surface curves run along `n_a × n_b`.

### Sampled contacts

Splines, B-spline and marched curves, and every curve against an extrusion or
a B-spline surface, have no polynomial of low degree: their signed distance is
sampled (`intersect/sampled.rs`). The samples stand closer than a twentieth of
the smallest radius of both, so that between two of them the distance has one
extremum at most; a blade with an edge of 0.2 mm asks for one every hundredth
of a millimetre.

Such samples are needed only near the surface. The distance is 1-Lipschitz: a
point `d` away meets nothing until the curve has run `d`. The list of samples
is halved again and again; where the distance in the middle of a stretch is
more than 1.5 times what the curve can run to its ends, plus twice the width in
which touching points are looked for (2000 `LINEAR`), the rest of the stretch is
left out. The contacts found are those of the full list. The halving asks
whether the operation was stopped.

A contact is then closed in on by bisection. Within 100 `LINEAR` of a B-spline
surface the foot of the next place is followed from the last one, not looked
for over the whole surface: on a large fitted loft that search is what a ray
cost.

## 3. Curve / surface

Every analytic surface is algebraic (plane 1, quadrics 2, torus 4). On a line
`P(t) = O + tD` the equation is a polynomial in `t`; on a circle or ellipse
`P(t) = C + U cos t + V sin t` it becomes, with `w = tan((t − c)/2)`, a
polynomial of twice the degree. Two charts (`c = 0, π`, `w ∈ [−1, 1]`) keep
the substitution well conditioned. Coefficients are exact (homogeneous
coordinates `X(w)/q(w)` pushed through `qⁿ·F(X/q)`), lines expanded around the
point nearest the surface's origin.

1. **Coincidence:** the restricted equation has degree ≤ 8; if the curve is
   within `LINEAR` at `16·deg + 18` spread samples it lies in the surface
   (`on_surface`).
2. **Candidates:** real roots and extrema of the polynomial by derivative
   recursion (between consecutive roots of `p'` the polynomial is monotone:
   at most one root, found by bisection). No root is missed; no starting
   guesses. Extrema within `1000·LINEAR` are refined by golden section on the
   exact distance (tangent contacts).
3. **Bands and classification** as in §2.

The polynomial only proposes; every decision is on the exact distance. The
cone's other nappe is rejected automatically (its points are far from the
nappe), the apex is `Singular`.

| Curve \ surface | Plane | Cylinder | Cone | Sphere | Torus |
|---|---|---|---|---|---|
| Line | degree 1 | 2 | 2 | 2 | 4 |
| Circle | 2 (half-angle) | 4 | 4 | 4 | 8 |
| Ellipse | 2 | 4 | 4 | 4 | 8 |

All 15 pairs: exact polynomial + certified isolation ("closed form" in the
sense that no iteration can fail; there is no separate numeric fallback).

## 4. Curve / curve

- **Same carrier** (collinear lines; the same circle / ellipse, any
  parametrisation, either orientation): `Overlap`s with the exact map
  `tb = ±ta + offset` (periodic windows split and re-merged); ranges that
  only touch end to end give a `Tangent` hit.
- **Line / line:** closest points in closed form; within `LINEAR` a hit with
  the band `±√(LINEAR² − gap²)/sin θ`.
- **Any curve A / conic B:** a point within `LINEAR` of B is within `LINEAR`
  of B's plane and of the right cylinder over B (circular → `Cylinder`,
  elliptic → an internal implicit, degree 2). If A lies in B's plane the
  contacts are A ∩ cylinder(B) and their transversal / tangent class is the
  planar crossing / touching. Otherwise, inside each band of A ∩ plane(B),
  the true distance to B is minimised (candidates: the band's contact and
  A ∩ cylinder(B) inside the band). In space, `Tangent` means parallel
  tangents (sine < 1e-6).
- **Intersection curve or spline / any curve:** the sampled curve's
  distance to the other is minimised around every sample minimum; a run of
  samples within `LINEAR` longer than `10·LINEAR` is a shared piece (two
  contacts, at its ends) only when the curves stay within `0.1·LINEAR`
  inside it. Two curves that touch tangentially (a fillet's run-out curve
  on a boss beside the circle where a face square to the boss axis meets
  it) are also within `LINEAR` over a run of about `√(2ρ·LINEAR)`; that
  run's ends are taken where the curves are `LINEAR/2` apart, so the short
  piece both curves then share as one edge stays well within the
  tolerance of both curves' surfaces.
- **`min_distance`:** branch and bound on `a`'s parameter with the Lipschitz
  bound `|P_a'|·h/2`; exact for lines and circle arcs (for an ellipse arc `b`
  the closest point within the arc is approximated by the nearer end when the
  global closest point is outside the arc).

Pairs: line/line closed form; line/circle, line/ellipse, circle/circle,
circle/ellipse, ellipse/ellipse — coplanar or in general position — through
the curve / surface layer (complete); overlaps for all same-carrier pairs.

## 5. Surface / surface

Order: validate → coincidence → closed form → general method. The inputs
are ordered plane < cylinder < cone < sphere < torus, and uv / orientation
are swapped back, so `surface_surface(a, b)` and `(b, a)` agree.

### Coincidence

Same plane (Same / Opposite by the normals), same cylinder (parallel axes on
one line, equal radii), same cone (same apex, same opening direction, same
`|α|`), same sphere, same torus (axis either sense). Curved surfaces always
have outward normals, so they coincide as `Same`. Two cones with one apex and
opposite openings are not coincident (they share the apex point). A
B-spline surface coincides with a plane when all its control points lie
on it, with a cylinder when a grid of four points per knot span lies on it
with radial normals; both are oriented by the normals.

### Cache

`surface_surface` keeps its recent results in a bounded cache (512
results, emptied when full) keyed by a 128-bit digest of both surfaces'
definitions (the tessellation cache's `hash_surface`). Exact results
(closed forms, coincidences) are complete in every region and are kept by
the surfaces alone; traced results and empty ones are kept with the
region. The same pair of faces meets again and again: a preview and its
OK, the deep check of a boolean's result, the rebuild after an edit that
left the faces where they were.

### Closed forms

| Pair | Special positions → exact result |
|---|---|
| Plane / plane | parallel: nothing (or coincident); else a line |
| Plane / cylinder | ⟂ axis: circle (coaxial); ∥ axis: 2 lines / tangent line / nothing; oblique: ellipse `a = r/|n·z|`, `b = r` |
| Plane / cone | ⟂ axis: circle / apex point / nothing; through the apex: 2 rays / tangent ray / apex point (rays are `Line`s with range `[0, ∞)` and the apex is a `Junction`); cutting every generator of the nappe: ellipse (major axis from the two generators in the meridian plane, minor from the circle through the centre); parabola / hyperbola: **general** |
| Plane / sphere | circle / tangent point / nothing (coaxial) |
| Plane / torus | ⟂ axis: up to 2 circles, tangent circle; containing the axis: 2 tube circles; bitangent through the centre (`|n·z| = √(1 − r²/R²)`): the two **Villarceau circles** (radius `R`, centres `±r` along the plane's trace in the equator) with their 2 crossing points as junctions; otherwise **general** |
| Coaxial surfaces of revolution (cylinder, cone, sphere centred on the axis, torus, plane ⟂ axis; sphere / sphere always) | intersections of the meridians in the half-plane `(ρ ≥ 0, h)`: line / line, line / circle, circle / circle with tangency by `LINEAR` → circles of latitude (`Tangent` where the meridians touch), points on the axis |
| Cylinder / cylinder | parallel axes: 2 lines / tangent line / nothing (circle / circle in the cross-section); equal radii and crossing axes: 2 ellipses in the bisector planes, 2 junctions; otherwise **general** |
| Cone / cone | common apex: 2 rays / tangent ray / apex point (two small circles of the unit sphere); otherwise **general** |
| Sphere / torus | sphere of radius `r` centred on the core circle: the tube circle, `Tangent`; otherwise **general** |
| Cylinder / cone, cylinder / sphere, cylinder / torus, cone / sphere, cone / torus, torus / torus (not coaxial) | **general** |

Closed forms whose conics are larger than `MODEL_SIZE` (nearly special
positions, e.g. cylinders crossing at 1e-7 rad far away) go to the general
method; lines entirely outside the model space are dropped.

### General method (`ssi_general.rs`)

`S` = the better-bounded surface (sphere / torus before cylinder / cone
before plane), `O` the other; `f(u, v)` = signed distance of `S(u, v)` to
`O`. The parameter rectangle of `S` that can reach the region is subdivided
(an initial grid of roughly square cells, then quadtree):

- **Empty cell:** `|f(centre)| > ρ` (ρ bounds the patch's ball: Lipschitz),
  or the second-order bound `|f| > sin φ·ρ + (κ_S/2 + κ_O)·ρ²` (φ between the
  normals; valid while `ρ·κ` is small), or the ball misses the region.
- **Regular cell:** the normal cone of the patch and the normal cone of `O`
  within `2ρ` of it (from the reach of `O`) are disjoint, also after flipping
  one. Then the surfaces are nowhere tangent over the patch, so no
  intersection component is a closed loop inside the cell (Sederberg-type
  loop test): every component through the cell crosses its boundary. The
  boundary consists of iso-parameter **lines and circles**, intersected with
  `O` by the complete curve / surface layer → a seed on every component.
  Each side is computed once; sides far from `O` are skipped. A cell that
  reaches out of the region may meet a component only outside it although
  the component passes through the region between its sides (such as a
  hub cone's hyperbola through a blade's small end face): a side seed
  outside the region but within twice the cell's radius of it is traced
  in the region grown by that much (`Tracer::enter`), and the first
  traced point inside the region becomes the seed.
  A component also ends where the patch `O` does, if `O` is a B-spline surface:
  across a strip narrower than the cell (the blunt nose of a thin wing, 0.6 mm
  wide, on a body of 90 mm radius) it has both ends inside the cell. So the
  edges of `O` are intersected with `S` as well and give seeds in the regular
  cells (`edge_seeds`).
- **Critical cell** (normal cones overlap, cell at the smallest size
  `2e-3 × scale`): tangent points are solved for (Newton on `∇f = 0`;
  accepted when `|f| ≤ LINEAR` and the normals are parallel to 1e-6); a 5×5
  sign grid seeds loops smaller than the cell. A tangent point with a
  degenerate Hessian (tangency along a curve that is not a closed form) is
  `Uncertain`. Saddle points (det < 0) and cone apexes on the other surface
  are **junctions**; extrema are isolated touching points.

Every seed is refined onto both surfaces and, unless it lies on a traced
branch or next to a junction, traced in both directions. Whether it lies on a
branch is asked of the curve itself where the chords of the branch's skeleton
stand further from it than the width that tells branches apart:

- predictor `x + h·T` (`T = n_a × n_b`), corrector `refine_point` in the
  plane ⟂ `T` (Newton on the two tangent planes plus the plane; alternating
  projections where the normals are parallel);
- step accepted when the chord length is in `[0.3h, 2h]`, the tangent turns
  less than 0.1 rad, the chord's midpoint refines within the sagitta that
  turn allows (**branch jumping**), and `n_a × n_b` keeps its orientation
  relative to the travel (it reverses only through a tangent point);
- `h ≤ φ/(4κ)` where the normals differ by φ and turn at most at rate κ: a
  tangency (where branches meet) cannot be stepped over at near-singular
  necks;
- step length: at most a twentieth of the smaller radius of curvature and a
  sixteenth of the region. For planes, cylinders, cones, spheres and tori
  that radius is the surface's own; on an extrusion, a sweep or a B-spline
  surface it is the local one (the larger principal curvature at the
  current point, never below the surface's bound), and κ above is local
  too. A thin elliptic tube (an oblique sweep or pad of a circle, 16 by 1.6
  across) bends sharply only at its narrow ends; with the surface's
  smallest radius as the step everywhere, its intersection with
  cylinders
  would take over ten thousand points and minutes;
- ends: back at the seed (`Closed`), leaving the region (cut exactly at the
  box, `Region`), reaching a junction (`Point`), a reversal of `n_a × n_b`
  (a tangent point found while tracing: located, added as a junction; when the
  steps get too small in front of one, it is looked for as far ahead as the
  angle between the normals needs to fall to nothing);
  `Uncertain` when the step falls below `10·LINEAR` or the surfaces stay
  nearly tangent for a long way.

#### Free-form surfaces bend in places

The bounds of a cell (its normal cone, the bending of both surfaces beside it)
rest on the largest curvature. For a B-spline surface that is the curvature of
the **part** in question (`bspline/surf/bends.rs`): of the cell on the surface
that is subdivided, and on the other one of the part within reach of the foot of
the cell's centre. The skin of a wing bends to a few millimetres at the nose and
is almost flat elsewhere. With the nose's bound everywhere, two wing halves that
meet in their mirror plane at a few degrees were cut into more than 400 000 cells
along the whole root and refused. Now only the nose is cut finely.

- The samples are those of `min_radius` (up to four per knot span), kept on their
  grid with the same halving for what lies between them. A part takes one more
  sample on every side, and its bound is never looser than what the samples in it
  say, nor tighter than that of the whole surface.
- How far a distance reaches in the parameters follows from the least length
  `|Su x Sv| / |Sv|` over the part, which is grown until it holds its own reach.
  Where it does not settle (beside a pole) the bound is the whole surface's.

### Extrusion against a quadric (`ssi_extrusion_quadric.rs`)

An extruded spline `E(t, h) = P(t) + h·Z` (the side of an oblique pad, or
of a profile translated along a line by a Rib) against a cylinder, cone
or sphere in any position has no conic closed form, but it has one along
each ruling: with the quadric `Q(x) = (x−o)ᵀM(x−o) + 2kᵀ(x−o) + c`,
`Q(P(t) + h·Z) = α·h² + 2β(t)·h + γ(t)` with `α = ZᵀMZ` the same for every
ruling. Each ruling meets the quadric at the roots of that quadratic: two
where `D(t) = β² − αγ > 0`, none where `D < 0`; the two root branches join
at the folds `D = 0`, so an interval of `D ≥ 0` between two folds is one
closed loop, and one without folds on a closed spline is two loops.

- `D` is sampled along the spline (its turning samples, each span cut in
  eight); the folds are bisected to rounding; the points are the roots in
  closed form (the cancellation-free root and the other by Vieta), the
  double root at a fold. No marching and no projection onto the spline.
- The skeleton is bisected in `t` until each chord turns by at most the
  tracer's 0.1 rad (its sagitta) and is at most a sixteenth of the region;
  it is cut exactly at the region's box (bisection on the branch). The
  result is a `MarchedCurve` on the extrusion itself, like the general
  method's, so everything downstream is unchanged.
- Left to the general method (the extrusion's B-spline form, subdivided):
  a ruling nearly along a generator (`|α| ≤ 1e-6`), a local extremum of
  `D` near 0 that bisection finds at or across 0 (a small loop between
  samples, or a tangency of the surfaces where branches meet), a point in
  the region on a cone's other nappe or at its apex.
- When the general method does run on the B-spline form of an extrusion
  (a torus, another extrusion), the curves are traced and kept on the
  extrusion itself: the same points, and a projection onto a planar curve
  instead of onto a B-spline surface at every refinement.

This closed form matters for thin oblique tubes (a circle padded obliquely,
or swept with Keep angle along a line, 16 by 1.6 across): marching the B-spline
form to unite one with cylinders takes more than a minute.

### Contacts that are known (`known_contact.rs`)

Surfaces that touch along a curve are refused by the general method: it cannot
tell one curve from none or two. Often the curve is known, because it is an
edge of one of the faces: a wall and the fillet of the other half of a cut body,
two tubes put end to end whose directions differ by 1e-4 rad. The booleans know
such edges (an edge of one face that lies in the other face's surface, the
surfaces at an angle below 1e-2 there) and hand them to
`surface_surface_beside`.

What has to be shown is that nothing else is near. `KnownContact::along` looks
at the gap between the surfaces beside the curve, on both sides, at up to 97
places: from within the tolerance it must grow steadily, to one hand along the
whole curve on each side, to ten tolerances or more. The largest radius where it
does is a **tube** round the curve. The subdivision leaves out cells within the
tube, and curves found wholly inside it are not cut: the edge stands for them.
A dip of the surfaces through each other of less than the tolerance is not told
from a contact, which is the kernel's rule for points everywhere. Where the gap
does not grow so (the curvatures change places along the curve, a second curve
runs close by) there is no tube and the pair is refused as before.

The curve is followed past the ends of the edge as far as it lies on both
surfaces: the edge ends at the cut, the touching does not.

Most of the work is projecting points onto free-form surfaces. The middle of
the edge is asked first, which settles the faces that cross there. The gap is
then looked at from every fourth place; the places between are asked only where
two neighbours differ (another radius, a gap more than twice the other). What
was found is kept by the surfaces, the edge and the region, and so is the
intersection beside it: the preview and the OK of a fillet ask the same.

### A graph over one parameter (`ssi_graph.rs`)

A thread is a profile swept along a helix. Tracing its flank against the
shank's cylinder fails: the tracer follows the coil past the end of the
flank to the limit of the surface's extension. The flank's lines across the coil all run through the cylinder,
which settles the whole intersection: when the signed distance to an
analytic surface `O` only grows along every parameter line `t = const` of
a B-spline surface `S(w, t)`, each line meets `O` at most once. There is no
closed loop and no branch point, and the intersection is the curve `w(t)`
over the intervals of `t` where the two ends of the line lie on different
sides of `O`.

- **Condition:** the sine between the line and `O` is at least 0.002 on a
  grid of 3 intervals per knot span along the lines and 4 across, with one
  sign, and changes by at most half between neighbours. Both directions
  are tried: a slanted flank meets an end plane along its profile lines, a
  square thread's flank along the coil.
- **Points** are solved on their line by a bracketed secant search; the
  ends of an interval by bisection in `t`. Nothing is marched. The curve
  runs a thousandth of the domain past the ends of the surface (at most
  half its extension), so it crosses the face's boundary.
- **Between two grid lines** the curve may lie wholly: on a narrow strip
  crossed far from square (the edge of a blade against its hub) one line
  ends before `O` and the next starts past it. A line between them meets `O`
  in its middle: it is found by bisection and added to the grid. In the same
  way a curve that passes through a region narrower than the grid lines are
  apart is followed to its nearest place to the region.
- The skeleton is bisected as for the extrusion against a quadric; the
  result is a `MarchedCurve`.
- Left to the general method: anything else, among it an end of the lines
  that comes near `O` between two grid points without a change of side.

A long coil also comes near itself. The extension of a thread's wide foot
runs onto the next turn, so a point has two answers on one surface;
`BsplineSurface::project` prefers the one inside the domain when both are
about equally near (twice the sweep's own tolerance), and looks beyond the
four nearest seeds when they lead only to the extension or to a place well
off the point. The seeds reach into the extension too, one per length of the
end span up to half of it, where the tracer stops: without them a point on the
extended end of a long face (a volute's scroll passing over its own start) is
projected onto another part of the face, and the trace gives up.

At a pole a whole row of the parameters is one point, so all four nearest seeds
can be that point and say nothing about the way round. Then the four nearest seeds
that are not the pole are searched too (`beside_a_pole`).

### Swept fillets turned about an axis (`ssi_revolved.rs`)

A fillet round a circular edge whose ball reaches the axis is a
`Surface::Sweep` on a horn or spindle torus ([shell.md](shell.md) §1.5).
Against a surface of revolution about the same axis it goes through the
coaxial closed form like a torus; circles that lie on the tube but not on
the arc the sweep covers are dropped.

### The general curve: `MarchedCurve`

- `points` (on both surfaces), `uv_a`, `uv_b` (unwrapped along the curve:
  continuous across seams; at a pole `u` from the neighbour), `params`
  (cumulative chord length, ≈ arc length), `start` / `end`
  (`Closed | Region | Point(junction)`), `deviation` (largest distance between
  the skeleton and the true curve at the chord middles).
- `eval(t)`: interpolate the skeleton, then `refine_point` in the plane ⟂
  the chord through the interpolated point. Every evaluation is on both
  surfaces to ~1e-12 mm, independent of the skeleton spacing; the map is
  continuous and monotone. Also `tangent`, `uv` (pcurves on both faces),
  `project`, `reversed`, `swapped`, `range`.
- **Why this representation.** Alternatives considered: (1) a polyline with a
  per-edge tolerance — simple but every vertex / split would carry the
  polyline error (~1e-3 mm) into the model; (2) a cubic B-spline fitted to
  the marched points — smooth, but its points are
  only within the fit tolerance of the surfaces, which again forces per-entity
  tolerances, and fitting adds a new failure mode; (3) the exact implicit
  definition only (point = intersection of the two surfaces near a seed) —
  exact but without a parametrisation. The chosen form is (3) with the
  skeleton as the parametrisation: exact to rounding, a parameter for
  splitting and ordering, pcurves for the faces for free, and the skeleton
  `deviation` tells a tessellator or a B-spline export how far the polyline
  may be from the curve. A fitted B-spline could serve as a display *cache*
  without changing the definition.

### Points along an edge

An edge on a marched curve is walked many times: by the check of a solid, by
the boolean that takes it, by the check of the result, by its triangles.
Every point off the skeleton is refined on both surfaces, and on a free-form
surface the plain closest-point search starts from a grid over the whole
surface and runs several times. Three things keep that down, none of which
changes what is accepted:

- `MarchedCurve::eval_uv` gives the point together with its parameters on
  both surfaces, which the refinement ends with (at a skeleton point: the
  stored ones). `tangent`, `eval_d1`, `tangency` and `sample_params` use
  them instead of searching again.
- `along.rs` (`Along`): the parameters of a run of points on one surface.
  The next point is searched for from the parameters of the one before; the
  answer counts only when it is on the surface within `tol::LINEAR` and
  inside the parameter rectangle, else the full search runs.
- `marched_samples.rs` (`sample_points`): the points of an edge at
  `sample_params` are kept by a digest of the curve, the range and the
  fineness (at most 2^20 points, those not used lately dropped).

`chart::on_side` moves a boundary point onto a side of the parameter
rectangle it lies on. A side whose control points' boxes are all farther
away than the tolerance is not searched.

## 6. Robustness: what is classified how

| Situation | Handling |
|---|---|
| Near-tangent curve / surface | One contact per band; `Tangent` / `Transversal` by the sides; `angle` reports how grazing |
| Curve within tolerance of a surface | `on_surface` (coincidence by many samples on an algebraic curve) |
| Near-parallel axes / normals | `tol::ANGULAR`; just outside it the general method (no huge conics) |
| Coaxial within `LINEAR` / `ANGULAR` | closed form (circles exact on the reference surface, within ~`LINEAR` of the other) |
| Apex | `Singular` contacts; junction of rays; marched branches end at an apex on the other surface |
| Poles | `uv` with `u = 0` at the pole (curve / surface); pcurves take `u` from the neighbour |
| Seams | parameters in `[0, 2π)`; bounded ranges across the seam; marched uv unwrapped |
| Range ends | snapped exactly onto the end within `LINEAR` |
| Tangency along a non-closed-form curve | `Uncertain` |

## 7. Limits

- **General method is not proven complete** in two corners: (a) loops
  smaller than a critical cell (`2e-3 × scale`) that do not change sign on its
  5×5 grid and whose interior extremum Newton does not reach; (b) tangent
  points that Newton (16 steps from the cell centre) misses — then the
  branches still end at the place where `n_a × n_b` reverses (located by a
  1D search), so the topology stays right, but the point is approximate
  (within the marching step). The completeness tests (dense sampling on 100
  random pairs, 120 near-tangent constructions) find no missed point.
- **Uncertain cases** (explicit errors): tangency along a curve that is not
  one of the closed forms or a known contact (e.g. a sphere inscribed in a
  cylinder but 3e-6 off its axis; almost the tube sphere of a torus);
  subdivision deeper than 400 000 cells.
- Two equal cylinders with axes crossing at a small distance (skew, 3e-6)
  give the right curves (one loop / two loops); the necks are traced with tiny
  steps.
- Cost: well-separated pairs take ~1–10 ms; near-tangent pairs up to ~1 s
  (subdivision near the tangency).
- No Monge-type closed forms beyond the equal crossing cylinders (cylinder /
  cone or cone / cone circumscribed about a common sphere give planar conics
  that are marched, with their junctions).
- `curve_curve` in space reports `Tangent` by tangent directions (sine <
  1e-6); there is no band-based classification there.
- **Swept surfaces** (`Surface::Sweep`, fillets and chamfers along closed
  chains) are intersected through their exact rational B-spline form
  (`SweepSurface::to_bspline`, cached; `curve_surface::intersectable`), so
  they take the B-spline paths of §3 and §5 (booleans.md §15).

A marched curve is an edge curve of the kernel: `Curve::Intersection(Arc<MarchedCurve>)`.
How the booleans use these results is in [booleans.md](booleans.md).

## 9. Tests

In each module (`cargo test -p kangal-geom intersect`):

- `poly`: random polynomials up to degree 8 (all roots found), double roots
  as extrema, degenerate inputs.
- `implicit`: signed distance equals the distance with the normal's sign;
  chart polynomials have the sign of the distance.
- `curve_surface`: every pair with special positions (tangent, coincident,
  through the apex and the poles, seams, inner and outer torus equators,
  Villarceau circles), bounded ranges and end snapping, invalid input; 600
  random pairs against a dense sign-change sampling; 400 tangent lines moved
  by 0, ±0.5e-6, ±1e-3 along the normal; rigid motions.
- `curve_curve`: all pairs, coplanar and in space, tangencies, overlaps
  (reversed, rotated parametrisation, arcs across the seam), 300 random
  pairs of curves through a common point (+ symmetry, rigid motions),
  `min_distance` against sampling.
- `surface_surface`: coincidence, every closed form with its special
  positions, general pairs (loop counts), tangent general positions
  (isolated points, figure eights with junctions), rigid motions and
  symmetry, completeness by dense sampling (100 random pairs, both
  directions), 120 near-tangent constructions (≤ 5 % `Uncertain`, every other
  answer verified and complete), almost-special positions (verified or
  `Uncertain`).
