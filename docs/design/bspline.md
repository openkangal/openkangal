# B-spline and NURBS geometry

Module: `crates/kangal-geom/src/bspline/`. The B-rep uses these curves and surfaces for
fillets and chamfers along general edges ([fillet-general.md](fillet-general.md)):
`Curve::Bspline` (a 3D B-spline contact edge) and `Surface::Sweep` (a
periodic-in-u, quadratic-in-v rational swept face, `sweep.rs`). The general free-form
face, `Surface::Bspline`, is described in [nurbs-face.md](nurbs-face.md).

## Why

A fillet or chamfer face along an ellipse or a marched intersection edge is
not a plane, cylinder, cone, sphere or torus. Such faces, and the edges they
create, need a general free-form representation. Non-uniform rational
B-splines (NURBS) cover them and also represent every analytic curve and
surface of the kernel exactly, so later code can treat every face the same
way when it has to.

## Representation

### Curves

`Bspline<P>` is generic over the point type (`DVec3` for space curves,
`DVec2` for parameter-space curves and sketches): degree `p` (1..=15),
`n` control points, optional positive weights (present = rational), and
`n + p + 1` non-decreasing knots.

`C(t) = Σ N_{i,p}(t) w_i P_i / Σ N_{i,p}(t) w_i`, `t ∈ [u_p, u_n]`.

- **Clamped:** first and last `p + 1` knots equal; the curve starts at the
  first control point and ends at the last. Inner knots repeat at most `p`
  times.
- **Periodic:** `m = n − p ≥ 2` distinct control points, the last `p`
  repeating the first `p` (also the weights), knot spacing periodic with the
  period `u_n − u_p`. Closed, as smooth at the seam as at any simple knot.

A `Bspline` is checked at construction and immutable; a value that exists
is valid (`BsplineError` says what was wrong). Serde reads go through the
same checks.

### Surfaces

`BsplineSurface`: degrees `[p, q]`, clamped knot vectors in both directions,
`count_u × count_v` control points stored row by row (`i·count_v + j`, `i`
along `u`), optional positive weights. Each direction is clamped or periodic
([nurbs-face.md](nurbs-face.md) §1).

## Evaluation

- Basis functions by the Cox–de Boor triangle on the knot span of `t` (the
  span to the right at a knot; the last non-empty span at the end of the
  domain). Derivatives from the lower-degree basis functions.
- Rational curves and surfaces are evaluated in homogeneous coordinates
  `(wP, w)` and divided with the quotient rule: curves up to the second
  derivative, surfaces up to the first partials.
- Surface normal `S_u × S_v` normalised; at a degenerate point (sphere pole,
  cone apex of a converted patch) the limit is taken a little way into the
  domain.

## Operations

| Area | Operations |
|------|-----------|
| Refinement (`refine.rs`) | knot insertion (Boehm), knot refinement, segment `[a, b]`, split, opening a periodic curve, Bezier pieces, degree elevation, reversal |
| Queries (`query.rs`) | control-hull box and a tight box, tessellation within a chord tolerance, closest point / point inversion, arc length, curvature, monotone spans |
| Exact forms (`conic.rs`, `surf.rs`) | line segment, circular and elliptic arc; plane, cylinder, cone, sphere and torus patches |
| Fitting (`fit.rs`) | interpolation (end tangents optional, open or periodic, at given parameters), adaptive approximation within a tolerance |
| Intersection (`trace.rs`) | marching a surface / surface intersection, fitting it with two pcurves |
| Planar (`isect2.rs`) | 2D curve against line, circle, curve, itself |

All refinement works on homogeneous points, so it is exact for rational
curves.

### Exact forms and parameter maps

Arcs are rational quadratic pieces of at most 90° each, joined with double
knots at the angles of the joints (so knot values are angles). Between the
joints the NURBS parameter is not the angle; `ArcMap` converts in closed
form with the half-angle relation of a symmetric quadratic arc,
`tan((θ − m)/2) = tan(δ/4)·(2s − 1)` (`m` the middle angle of a piece of
angle `δ`, `s ∈ [0, 1]` the fraction of the piece). Lines, the axial
direction of cylinders and cones, and planes keep their parameter
(`ParamMap::Same`).

The analytic surfaces other than the plane are surfaces of revolution: the
unit circle arc in `u` times a meridian profile `(ρ, z)` in `v` (segment for
cylinder and cone, circular arc for sphere and torus), control points
`O + ρ_j(U_i.x X + U_i.y Y) + z_j Z`, weights `w_i w_j`. The product of the
two rational functions is the surface point, so the form is exact.
`Patch` carries the surface with its `u` and `v` maps.

### Closest point

Curves: samples on every knot span; each sampled local minimum of the
distance, and each sign change of `C'·(C − q)` between samples, seeds a
safeguarded Newton iteration in its bracket. Surfaces: samples on every
knot span pair seed a Gauss–Newton iteration on the tangent plane, clamped
to the domain; the best of four seeds wins. Both invert evaluation for
points on the geometry.

### Fitting

- **Interpolation:** chord-length or centripetal parameters; clamped curves
  with knots averaged from the parameters, periodic curves with knots at the
  parameters (odd degree) or between them (even degree). End tangents add
  derivative rows. The collocation systems are banded (cyclic banded when
  periodic, with the unknowns rotated so the band follows the diagonal) and
  solved by sparse elimination without pivoting, checked by the residual,
  with dense elimination with pivoting as the fallback.
- **Approximation:** adaptive interpolation of a reference curve `f(t)`:
  samples start even, the fit is checked at the quarter points of every
  sample interval (distance from `f(t)` to the fit by a local closest-point
  search), intervals beyond the tolerance get a sample in their middle, and
  the fit is redone. The achieved deviation is reported; a tolerance that
  cannot be met (sample budget, intervals as short as `tol::LINEAR`) is an
  error carrying the best deviation.

### Intersection curves

`march(a, b, seed, region, tol)` steps along `n_a × n_b` from the seed
refined onto both surfaces (`intersect::refine_point`): the prediction
`x + h·t` is refined onto both surfaces in the plane perpendicular to `t`;
the step is accepted when the tangent turns less than 0.25 rad and the error
a cubic through points of that spacing would make, `5/384 · h⁴ · κ³` (κ from
the turn), is within `tol`. The march ends back at the seed (closed) or on
the boundary of the region (open, then also run backwards).

`fit_intersection` interpolates the marched points with a cubic over
`[0, 1]` (periodic when closed) and the points' analytic `(u, v)` on each
surface with 2D cubics at the same parameters (unwrapped across seams; a
pcurve that does not close in the parameter plane, such as a loop around a
cylinder, is clamped with its ends a period apart). Every interval is
checked at its quarter points: distance to the true curve (the point
refined onto both surfaces), and between the curve and each surface on its
pcurve. Failing intervals get the true midpoint as a new sample.

`intersect_surfaces(a, b, region, tol)` takes the branches of
`intersect::surface_surface`, marches each from one of its points, and
fits it.

## Tolerances

- Point and fit distances use `tol::LINEAR` as the floor: a fitting or
  marching tolerance below it is refused, intervals as short as it are not
  split.
- Pcurve closure in the parameter plane uses `tol::CLOSE`.
- Knot comparisons within rounding (`1e-12` to `1e-13` of the parameter
  scale) and solver pivots (`1e-10` to `1e-13` of the row scale) are
  numerical-analysis guards, not modelling tolerances.

## Not built

- Marching through places where the two surfaces are tangent or branches meet at
  junction points: it stops with `TraceError::Tangent`.
