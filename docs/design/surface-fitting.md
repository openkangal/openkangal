# Design note: surface construction

- **Code:** `crates/kangal-geom/src/bspline/` (`space.rs`, `fit_surf.rs`,
  `compat.rs`, `skin.rs`, `offset.rs`), the free-form arms of
  `crates/kangal-kernel/src/shell/offset.rs`, tests in `bspline/tests_fit.rs`,
  `shell/tests.rs`, `shell/tests_freeform.rs`, `thickness/tests.rs` and the Shell
  and Thickness session tests.
- **Scope:** the construction tools that Multi-sections Solid, the surface
  tools ([surfaces.md](surfaces.md)) and the offsets of Shell and Thickness need: fitting
  a surface to points, making curves compatible, skinning through sections,
  the Coons patch, and the offset of a free-form face. It adds no tool of
  its own. Draft on a free-form face is not part of it.
- **Rule:** every routine either returns a surface within its stated
  tolerance or an error. Nothing is returned "roughly".

Written from the published mathematics: least-squares spline fitting with
the normal equations, global interpolation with averaged knots, knot
insertion and degree elevation, the bilinear Coons patch, the classical
offset surface `S + d·N` and its principal curvatures.

## 1. Spline spaces and the projector (`space.rs`)

A **`KnotSpace`** is the spline space of one direction: a degree, distinct
breakpoints with their multiplicities, clamped or periodic. It knows its
full knot vector (`knots`), its coefficient count (`count`), its spans
(`span_of`), sample parameters (`samples(per)`: every span cut into `per`
equal parts; `greville()`: one knot average per coefficient), and how to
change:

- `with_break(t, m)` adds a breakpoint;
- `elevated(q, extra)` raises the degree to `q` and every inner
  multiplicity by `q − p + extra`, so the space contains the old one (and,
  with `extra = 1`, functions one order less smooth at the old knots);
- `extended(lo, hi)` moves the clamped ends outwards.

`KnotSpace::of_knots` reads the space of an existing curve or surface
direction; `BsplineSurface::space(dir)` returns it.

A **`Projector`** is the least-squares fit of one space to values at fixed
sample parameters, factored once (banded Cholesky of the normal equations,
the band being `degree + 1` wide; periodic spaces fold the basis modulo the
count and fall back to a dense factor). `apply` maps sample values
(homogeneous `[wx, wy, wz, w]`) to coefficients. Two properties matter:

- **Pinned ends.** In a clamped space whose samples include both ends, the
  first and last coefficients are the end values and only the inner ones
  are solved. A boundary curve of a fitted surface then depends only on the
  samples on that boundary: two surfaces fitted to the same boundary data
  share the boundary exactly.
- **Reproduction.** Anything that lies in the space is reproduced to
  rounding. A surface is fitted separably (`fit_grid`: every row by the
  `u` projector, then every column by the `v` projector), which is the
  least-squares fit of the tensor-product space.

## 2. Surface fits (`fit_surf.rs`)

| Call | Does |
|------|------|
| `BsplineSurface::interpolate_grid(points, [p, q], parametrization, [closed_u, closed_v])` | passes exactly through a grid of points (`points[i][j]`, `i` along `u`). Parameters per direction are averaged over the rows (chord length or centripetal), knots are averaged from them (clamped) or uniform in the parameters (closed). Rows are interpolated first, then the columns of their control points. |
| `BsplineSurface::fit_grid(su, sv, us, vs, points)` | least squares in the given spaces, samples at `us × vs` (`points[i·vs.len() + j]`). Boundary rows are pinned (§1). |
| `BsplineSurface::approximate(target, su, sv, tolerance)` | adaptive fit of a function `uv ↦ point` (optionally with a weight: the fit is then rational with that denominator) within `tolerance`, see below. Returns `FittedSurface { surface, deviation }`. |

**Adaptive fit.** Each round interpolates the target at the Greville
points of both spaces (one sample per coefficient, so the projector solves
a square system), then checks the distance to the target halfway between
the samples: in `u`, in `v` and in both. Because the fit is exact at its
samples, a check between samples in one direction sees only the error of
that direction and marks that direction's span; a check between samples in
both directions marks both spans only where neither was marked on its own.
Marked spans are halved. When a round lowers the deviation by less than
20 % (a stall), every span of both directions is halved. The fit gives up
(`NotWithinTolerance` with the best deviation) after three stalls in a
row, or when nothing is left to refine. A direction whose refinement
would pass `MAX_FIT_COUNT` (1024) coefficients stays as it is while the
other one is still refined (the offset of a fillet swept
along a sampled spine has hundreds of C0 pieces along it and needs only a
few more across). Least squares with `degree + 1` samples per span was
rejected: it is not exact at its samples, errors of one direction leak into
the checks of the other, and the fit refines the wrong direction until it
stalls.

**Knot vectors.** Interpolation uses the averaged knots of the parameters
(Piegl–Tiller); an end with a derivative counts its parameter twice. The
adaptive fit starts from a given space (for an offset: the original's) and
only halves spans, so its knots stay nested in the start space.

**Boundary derivatives.** The clamped interpolation used by skinning
(`interpolate_hom`, crate-internal) takes an optional first derivative at
each end; skinning exposes it as `EndCondition::Direction` (§4).

## 3. Compatible curves (`compat.rs`)

- `make_compatible(&[BsplineCurve]) -> Vec<BsplineCurve>`: clamps periodic
  curves at their domain start, maps every curve to `[0, 1]`, raises all to
  the highest degree, makes all rational if any is (weights 1), merges the
  inner knots (each at its highest multiplicity; knots within `1e-12` are
  one) and inserts the missing ones. The result has one knot vector, bit for
  bit, and every curve keeps its shape and direction.
- `join_chain(segments, breaks, join) -> BsplineCurve`: one clamped curve
  from a chain (curve `k` over `[breaks[k], breaks[k+1]]`), `C0` knots at
  the joints, the weights of each curve scaled so the joint weights agree.
  Segments that do not meet within `join` are refused.

Both are exact up to rounding (reparametrisation is linear, elevation and
insertion keep the curve, scaling all weights of a rational curve keeps it).

## 4. Skinning and the Coons patch (`skin.rs`)

**Sections.** A `Section` is a chain of B-spline curves, open or closed.
`Section::from_curves(&[(Curve, t0, t1)])` converts kernel curves exactly:
lines and conics through their NURBS form (an arc is rational quadratic),
B-spline curves as they are. A closed section starts at its closing point
(`with_closing_point(p)`: the section is split there, `p` must lie within
`SECTION_JOIN` = 100·LINEAR of it) and runs in its own direction
(`with_reversed(true)` turns it).

**Coupling** (`SkinSpec::coupling`):

- `Ratio` (default): no coupling points; each section is spread over
  `[0, 1]` by arc length.
- `Tangency`: the coupling points are the joints where the tangent turns by
  more than `TANGENT_BREAK` (1e-6 rad).
- `Vertex`: every joint is a coupling point.

Every section must have the same number of coupling points
(`SkinError::CouplingCount` otherwise). Coupling point `j` of every section
goes to one common parameter, the mean of the sections' arc-length ratios
there; between coupling points the curves are spread by arc length. So
squares couple corner to corner, and a square to a circle couples with
`Ratio`.

**Surface.** Each section is joined (`join_chain`) over its parameters, all
are made compatible, and each column of homogeneous control points is
interpolated across the sections at averaged parameters
(`SkinSpec::parametrization`, chord length by default) with degree
`SkinSpec::degree` (3, lowered when there are fewer sections). The surface
passes exactly through every section; rational sections give a rational
surface whose weights vary across the sections only through interpolation
(exact when the weight columns agree, as for circles).

**End conditions** (`SkinSpec::start`, `end`): `Free`, or
`Direction(dir)`: the skin leaves the first section (reaches the last)
along `dir`, scaled by the chord to the next section.

**Held** (`SkinSpec::held`, `skin/held.rs`): a smooth skin through a wide
section close to a narrow one swings past the narrow one, and through itself.
Held, it runs between two sections as a cubic whose direction at each is the
travel there and, beside it, the harmonic mean of the ways before and after
(none where they are opposite). It stays between its sections and is tangent
across them, but its bend jumps there. Multi-sections solids take it only where
the smooth skin folds.

**Result** `Skin { surface, sections, closed, couplings }`: `u` along the
sections over `[0, 1]`, `v` across them over `[0, 1]`; `sections[k]` is
the `v` of section `k`; with closed sections the surface is closed in `u`
(its columns at `u = 0` and `u = 1` coincide, the seam is a clamped edge,
not a periodic direction); `couplings` are the `u` of the coupling rows.

**Coons patch.** `coons(c0, c1, d0, d1)`: `c0`/`c1` run along `u` at
`v = 0`/`1`, `d0`/`d1` along `v` at `u = 0`/`1`; the corners must meet
within `SECTION_JOIN`. The patch `S = R_u + R_v − B` (two ruled surfaces
less the bilinear patch of the corners) is built in the product of the
compatible boundary spaces, where it is exact: the four edges are the
boundaries. Rational boundaries are first approximated by polynomial ones
within 0.1·LINEAR. Only position (G0) is matched.

**Fill tangent to its supports** (`fill_with`): the Coons patch is
bent near every side that lies on a support, so that the fill leaves the
side across it in the support's tangent plane, at right angles to the
side (`±n × t`), as fast as the plain patch does. The sign takes the side
away from the support face's points (the face continues into the fill: a
dome on a cylinder's rim rises along the cylinder), else the side the
plain patch leaves towards, else the boundary's centre. Only removing the
normal part of the plain cross direction is not enough: it gives a zero cross
derivative wherever that direction is normal to the support (a lid on a
tube), and the patch folds back at its rim. The grid has an extra point a
tenth of a step inside each end, so the fit keeps the asked-for cross
direction (within 0.1°; the usual check of tangency is at 0.5°). Where two sides
meet tangentially (a fill on a circle) the patch is degenerate at the
corner, and the plain projection of a boundary point sewn on from a
neighbour strays inside the face; boundary points within the linear
tolerance of a side of a free-form face's parameter rectangle therefore
take that side's parameters (`chart::face_uv`, used by the measure, the
face charts and the boundary loops), so a fill measures the same alone
and joined.

`coons` and `fill_with` take four boundary curves that meet. Curvature
continuity, boundaries with other numbers of sides and inner points and
curves are the work of the Fill tool ([gsd-depth.md](gsd-depth.md) §2).

## 5. Offsets of free-form faces (`offset.rs`)

`BsplineSurface::offset(d) -> Result<FittedSurface, OffsetFitError>` and
`offset_sweep(&SweepSurface, d)` fit `O(u, v) = S(u, v) + d·N(u, v)`:

- **Tolerance.** `OFFSET_TOLERANCE` = 0.1·LINEAR (1e-7 mm): the distance
  between the fitted and the exact offset at the same parameters, checked
  between all fit samples. The kernel has one global tolerance and no
  per-edge tolerances, so an offset face must meet the exact offsets of its
  neighbours (planes, cylinders, other fitted faces) within LINEAR; a tenth
  of it leaves room for the edge curves and vertex solves.
- **Space.** The original's space with the degree raised to at least
  `OFFSET_DEGREE` (3) and every inner knot one multiplicity more (the
  normal loses one derivative, so the offset of a `C^k` surface is
  `C^(k−1)`), then refined adaptively (§2). A bicubic 20 × 16 mm patch
  offset by 1.5 mm takes about 65 × 50 coefficients. Quintic spans need
  fewer coefficients, but every later evaluation costs `(p + 1)²` terms
  and that dominates a shell (checks and booleans were 2–3 times slower).
- **Same parameters.** The fitted surface has the original's parameters
  over the original domain: an iso-curve of the original maps to the same
  iso-curve of the offset, which the solid offset uses for edges (below).
- **Rational surfaces** are fitted in homogeneous coordinates with the
  original's denominator: an offset that is itself a NURBS of the space
  (the offset of a rib's arc rows, a skinned circle) is reproduced exactly.
- **Extension.** Directions the surface extends past its domain (clamped,
  weights constant along them) are fitted over the extended domain, so a
  shell wall can reach a removed face moved outwards. The widest of 1, ¼
  and 0 of the extension whose offset does not fold is used.
- **Curvature refusal.** With the principal curvatures `κ` signed against
  the normal, the offset folds where `1 − d·κ` reaches 0. The offset is
  refused (`Vanishes { radius }`) where `1 − d·κ < CURVATURE_MARGIN`
  (0.02) on a grid of up to 200 samples per direction (inner domain, and
  the extension when it is used).
- **Swept fillet faces** (`Surface::Sweep`) are fitted in the sweep's own
  parameterisation: periodic in `u` over the sweep's period,
  cubic with one multiplicity more at every row knot (C1: the rows are C2,
  the normal loses one derivative) and C0 at the joints; across `v` one
  rational quadratic span with the sweep's own denominator as weight. A
  section is a circular arc whose normals meet at its centre, so its
  offset is the concentric arc with the same weights: three coefficients
  across instead of some fifty for a polynomial fit. The fit is checked
  against the exact offset also at `v` = 1/8, 3/8, 5/8, 7/8 (its own checks
  across one span lie at 1/4 and 3/4 only) and refined where it is off.
  If it fails, the general fit is used: non-rational, C0 at every row knot.
  A coarser start in `u` (a few spans, refined) stalls at about 2e-7 mm:
  the exact offset of the sampled sweep has a small kink at every row knot,
  so the rows cannot be fewer than about two per piece at
  `OFFSET_TOLERANCE`. `approximate_checked` takes such extra check
  parameters per direction.

**In the solid offset** (`shell::offset_surface`, `offset_solid`):
`Surface::Bspline` and `Surface::Sweep` faces are offset by these fits;
`Vanishes` becomes `Curvature`, a fit that does not converge becomes
`UnsupportedSurface` ("the offset of a free-form face could not be
fitted"). Spline extrusions have their own offset (`shell/spline_offset.rs`).
An edge that runs along an
iso-curve of a free-form face (a tangent edge between two rib faces, a
seam, a boundary) takes the same iso-curve of the offset face when it lies
on both offset neighbours; other edges are intersections of the offset
faces. A marched intersection branch that reaches an edge of a
B-spline surface without extension (the rational direction of a rib's arc
rows, which the offset keeps) ends exactly on that edge: the point of the
boundary iso-curve on the other surface is solved (`intersect::marched`),
because a march that stops a few smallest steps short (up to 1e-5 mm) is
too far from the vertex for the shell edge and the boolean imprint.
Shell and Thickness therefore work on free-form parts;
faces keep their names (the topology is unchanged) and the results pass
`check_solid_deep` and are watertight.

### Points beside a sharp edge

The search for the closest point of a surface (`bspline/surf/project.rs`)
starts from a grid of seeds. The nose of a blade or a wing turns by half a
turn between two of them, so the seeds nearest to a point beside it lead to one
side, and the other side is never looked for. `bspline/surf/tight.rs` notes
once per surface where the chords from seed to seed turn by more than half a
radian. A point that such a bend may be nearer to than what was found looks
along the bend in finer steps and starts again from the lowest places. A
surface without such bends pays nothing.

## 6. API for Multi-sections Solid

Everything is in `kangal_kernel::bspline`:

```rust
// Sections: kernel curves of the sketch or 3D wireframe, exact.
let s0 = Section::from_curves(&[(curve, t0, t1), ...])?      // BsplineError
    .with_closing_point(p)                                  // closed sections
    .with_reversed(false);
let spec = SkinSpec::default()                              // Ratio, chord length, degree 3
    .with_coupling(Coupling::Vertex)                        // or Ratio / Tangency
    .with_ends(EndCondition::Direction(n0), EndCondition::Free);
let Skin { surface, sections, closed, couplings } = skin(&[s0, s1, s2], &spec)?; // SkinError
```

- `surface: BsplineSurface` becomes the side face(s):
  `Surface::Bspline(Arc::new(surface))`. Its section edges are
  `surface.iso(1, sections[k])` (exactly the section), the coupling edges
  `surface.iso(0, couplings[j])`; with `closed` the seam is `iso(0, 0.0)`
  (`= iso(0, 1.0)`).
- Planar end caps are bounded by the first and last section curves.
- Errors are `SkinError` with the section index; `Display` gives the
  reason.
- `coons(c0, c1, d0, d1)` fills a four-sided gap; `make_compatible` and
  `join_chain` are there for callers that build their own surfaces;
  `BsplineSurface::{interpolate_grid, fit_grid, approximate}` fit points;
  `BsplineSurface::offset` and `offset_sweep` give offsets; `KnotSpace` and
  `Projector` are the low-level pieces.

## 7. Tests

`bspline/tests_fit.rs`:

- adaptive fit of a sphere patch (rational target) and a saddle within
  tolerance; a rational target in the space reproduced with its weights;
- grid interpolation through every point (chord length and centripetal,
  open and closed); least-squares grid fit pinning the boundary rows;
- compatible curves keep their shape;
- a skin through three circles is a surface of revolution; squares to a
  circle (open and closed, vertex coupling); closing points and
  orientation; an open skin through a line, an arc and a spline;
- the Coons patch has its four boundaries;
- the offset of a bicubic patch lies at the distance along the normals and
  grows into the extension; offsets of rational and periodic surfaces;
  refusal at a radius of curvature.

`shell/tests.rs` and `shell/tests_freeform.rs`: offsets of the NURBS block
top and of a tube face, a wall thicker than the tube's rounds refused, a
free-form block shelled open at its top and at its bottom (volumes against
Simpson integrals of the exact offset heights, 1e-7 relative), a free-form
tube opened at both ends (wall volume against `10·(L·t − π·t²)`), and a rib
along a spline opened at both ends (wall against full volume as
`(2² − 1.5²) / 2²`). `thickness/tests.rs`: the free-form top of the block
thickened and thinned. The session tests shell a rib along a spline (both ends
removed: a hollow bent pipe) and thicken its free-form side, by Pappus ratios
of mesh volumes. The larger ones run behind `--features slow-tests`.

The slow tests are slow because of what follows the offset, not the fit:
the fits take milliseconds, while `check_solid_deep`, the booleans and
above all `solid_properties` on B-spline faces take seconds each in the
debug build.

**Dense offsets.** The offset of a fillet swept along a sampled curve has some
2000 rows along it. Every step that would walk all rows per query is local to
the rows that matter: closest points skip runs of seeds by bounding spheres
(`bspline/surf.rs`); the periodic fit factorises only the envelope of its
banded normal equations with wrap-around corners (`bspline/space.rs`, a dense
Cholesky would be O(n³)); face measures run the inner antiderivative along the
direction with fewer knot pieces and find knot crossings once per face
(`measure/mod.rs`, `FacePlan`); intersections bound the curvature and speed of
a B-spline curve over the queried piece only (`sweep::min_radius_in`,
`speed_bound_in`).

Fitting that offset in the sweep's own parameterisation (§5) gives 1323 x 3
coefficients instead of 1983 x 67: the fit takes about 60 ms instead of 2 s,
the volume about 6 times less and the shell about half. The test
`the_offset_of_a_sweep_follows_its_parameterisation`: the offset of a tube
swept through 200 sections is rational with three columns, about two rows per
piece, within `OFFSET_TOLERANCE` of the exact offset on a grid four times finer
than the pieces, and on the tube of radius `r ± d` at the sections.

## 8. Limits

- Checks, booleans and exact volumes on B-spline faces are slow (seconds per
  call in the debug build); Shell and Thickness of free-form parts inherit
  that. On a dense swept face what is left of a shell is `check_solid_deep` and
  the boolean on the long faces (the sweep and its offset, some 660 pieces
  along). Fewer rows would need a sweep sampled more coarsely, since the exact
  offset of the sampled sweep has a kink at every row knot.
- A sweep with joints that are not tangent (G1) has no continuous offset; its
  fit fails.
- Joints between rib pieces are tangent only within the rib's fit; their
  offsets meet only as closely as the faces are tangent.

## 9. Scattered points (`fit_scatter/`)

`fit_scattered` lays a clamped patch through points that lie in no grid:

1. **First parameters** (`map.rs`): the places in the smallest rectangle of the
   plane across the mean direction of the surface, with 3 % left on each side.
   Allowed while no direction is more than 60 degrees from the mean.
2. **Patch** (`solve.rs`): `((1/N) A'A + m E) P = (1/N) A'Y`, `E` the integral of
   `S_uu^2 + 2 S_uv^2 + S_vv^2` with lengths as parameters. `m` is the smoothness
   times the ratio of the traces, so it has no unit. Above 0 it also makes the
   matrix regular where no point lies: a gap is crossed by the least bending.
3. **Feet**: four steps in the tangent plane for every point; one whose foot is on
   the border is left out of the next round. 2 and 3 until the mean changes by less
   than 1 %, eight rounds at most.
4. **Finer**: a span whose points lie more than 1.5 times the noise off (with a
   tolerance typed: more than half of it, and one of them past it) is halved in
   the direction along which their side changes least often. Never more control
   points than a quarter of the points; what stays coarse is counted.

A patch that folds where the points are is refused.

`pull_to_points` (`pull.rs`) moves the control points of a surface to scattered
points: the distance along the normal, a hundredth of the way along the surface, and
the second differences of the *change*. So the surface keeps its own shape where
nothing pulls. Rows of control points along a border can be held: one keeps the
place, two the tangent planes, three the curvature; points beside a held border pull
with the fourth power of the free share of the basis there.

Known answers: 2500 points with noise 0.02 on a patch of 8 by 8 control points give
it back within 0.0032 (noise times the root of 64/2500) times 1.5; the same patch
lifted by 1 mm comes back within 0.002.
