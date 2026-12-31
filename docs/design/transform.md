# Transformations of solids

Module `kangal_geom::transform`. The kernel part of Translation, Rotation, Symmetry,
Mirror, the patterns and Scaling.

## 1. Representation

`Transform { rot: DMat3, translation: DVec3 }` is an isometry `p ↦ rot·p + translation`.
`rot` is orthogonal, determinant +1 (a motion) or -1 (a mirror; `is_mirror()`).
Constructors: `identity`, `translation(v)`, `rotation(axis_origin, axis_dir, angle)`
(right-handed, `None` for a zero axis), `mirror(&Plane)`, `point_symmetry(p)`,
`from_parts` (checks orthogonality). `a.then(&b)` applies `a` first, then `b`;
`inverse()`; `point`, `vector`, `direction`. Scaling is a sibling type,
`Scaling` (§7), because it changes sizes and parameters and can fail.

`Solid::transformed(&t)` returns a new solid; `Surface`, `Curve`, `MarchedCurve`,
`Frame` and `Plane` have `transformed(&t)` too.

## 2. Naming rule

Vertex, edge, face, shell and lump `i` of the result is index `i` of the input
(same counts, same `start`/`end`/`seam`/`t0`/`t1`/`reversed`, same loop edges).
`kangal-core` can therefore keep every name across a transformation unchanged.

## 3. Motions

Every frame, point and direction is mapped by `rot`/`translation`. Nothing else
changes: parameters of surfaces and curves, edge ranges, loops, flags.

How the Part Design modes reach a motion: Point to Point is
`Transform::translation(p2 − p1)`; Axis-Two Elements and Three Points end in
an axis point, a unit direction and a signed angle, then the same
`Transform::rotation` as Axis-Angle (features.md §9). Every mode is a rigid
motion, so the naming rule of §2 holds for all.

## 4. Mirrors

Under a mirror the image of a right-handed frame is left-handed, and the image
of a loop runs clockwise seen from outside. The rules:

- **Frames** (cylinder, cone, sphere, torus): `x' = M x`, `y' = -M y`, `z' = M z`.
  This is right-handed. A surface point `P(u, v)` maps to `P'(-u, v)`: the surface
  is re-parametrised by `u ↦ -u`. The seam (`u = 0`) and the poles (`v`) stay where
  they are; radii, half angle and `v` ranges are unchanged.
- **Plane**: `x' = M x`, `y' = -M y`, so `P'(u, -v) = M P(u, v)`.
- In both cases the new surface normal is exactly the mirror image of the old
  one (`∂u' × ∂v'` flips twice), so **`Face::reversed` is kept**.
- **Curves** need only orthonormal axes, not a handedness: line, circle and
  ellipse keep their parameter (`x' = M x`, `y' = M y`), so every edge range
  `t0..t1`, closed edge and vertex pairing stay as they were. A circle's normal
  `x × y` becomes minus the image of the old one; it is only a convention for the
  sense of running and the kernel does not relate it to the faces.
- **Marched curves**: points, `params`, `deviation` and the end kinds are mapped
  or kept, both surfaces are transformed as above and the stored surface
  parameters are mapped by `Transform::map_uv` (`(u, v) ↦ (-u, v)`, plane
  `(u, -v)`), so the curve is still refined onto both surfaces.
- **Loops**: every loop is reversed, keeping its first edge first
  (`[c0, c1, …, cn] ↦ [¬c0, ¬cn, …, ¬c1]`, `¬` toggles `reversed`), so the material
  is again on the left. A seam is used twice by one face; both uses flip, the
  invariants hold.
- Shells, lumps and the Euler numbers are unchanged; volume sign and outward
  normals are preserved (the normal of face `i` is `M` of the old one).

Point symmetry is a mirror (determinant -1) and takes the same path.
A product of two mirrors is a motion and takes the motion path.

## 5. Accuracy

Everything is mapped by a rotation and an addition: errors are of rounding
size (about 1e-15 relative to the coordinates). The inverse restores the
original to within 1e-8 in the tests; far from the origin (`MODEL_SIZE`) the
rounding grows with the distance. Rotations from an axis and an angle are
orthogonal to ~1e-16, far inside `tol::PARAM`.

## 6. Limits

- No shear, no general affinity; scaling only as in §7.
- A transformed solid is a new, unrelated solid; combining it with the original
  goes through the booleans (tested: a box united with its mirror image, a
  cylinder with a translated copy, a sphere with its point-symmetric copy, a
  marched body with its mirror image). Coincident faces (a copy moved by exactly
  its own width) are handled by the booleans, not here.
- Tessellations of a mirrored marched edge sample the curve at slightly
  different points than the original (relative volume difference ~1e-6 at 64
  segments); the B-rep itself is exact.

## 7. Scaling

`Scaling` (module `transform::scale`) is a scaling about a centre `c` by a
factor `k > 0`:

- `Scaling::uniform(c, k)`: `p ↦ c + k(p − c)`.
- `Scaling::along(c, n, k)`: `p ↦ p + (k − 1)((p − c)·n)n`, `n` normalised.
  The plane through `c` normal to `n` stays fixed, distances from it are
  multiplied by `k`. `Scaling::about_plane(&plane, k)` is Scaling with
  a plane reference (`c` = plane origin, `n` = plane normal).

The constructors return `None` for a zero direction, non-finite input or
`k ≤ 0`. A negative factor is refused rather than given a meaning: uniformly
it would be a point symmetry times `|k|`, along `n` a mirror in the fixed
plane times `|k|`; a caller composes those with `Transform` (§4) explicitly.

`Solid::scaled(&s) -> Result<Solid, ScaleError>`. As for motions, vertex,
edge, face, shell and lump `i` of the result is `i` of the input, same
`start`/`end`/`seam`/`reversed` and loops; only edge ranges `t0..t1` change
(by the curve's parameter map). The determinant `k³` or `k` is positive, so
loops keep their sense and the image of the outward normal (along `L⁻ᵀ n`,
`L` the linear part) is the new outward normal with the same `reversed` flag.
`point`, `vector`, `map_uv(surface, uv)` (the surface-parameter map, `None`
for a refused surface) and `stretch()` (largest length factor) are public.

### Uniform: everything exact

Axes and directions are unchanged, only the origins move. Lengths times `k`:
line parameter `t ↦ k t`, plane `(u, v) ↦ k(u, v)`, cylinder and cone
`(u, v) ↦ (u, k v)` with radius `k r` (cone half angle unchanged), sphere and
torus radii times `k` with the same parameters, circle and ellipse radii
times `k` with the same angle parameter. Marched curves: points mapped,
`params` and `deviation` times `k`, stored surface parameters mapped as
above (the refined points map exactly, since a similarity keeps the plane
normal to a chord normal to the image chord).

### Along a direction: exact cases

With `L = I + (k − 1) n nᵀ`:

| Element | Result |
|---|---|
| Line | line, `dir' = L d / |L d|`, `t ↦ |L d| t` |
| Plane | plane, `x' = L x / |L x|`, `y'` Gram–Schmidt of `L y`; `(u, v)` mapped by the 2×2 matrix of `L x`, `L y` in `x'`, `y'` |
| Circle, ellipse | conjugate semi-diameters `L(a x)`, `L(b y)` brought to principal axes by a parameter shift `t ↦ t − φ`, `tan 2φ = 2 a₁·a₂ / (|a₁|² − |a₂|²)`; a circle when the axes come out equal (a circle whose normal is along `n` stays a circle with `φ = 0`), otherwise an ellipse |
| Cylinder, axis along `n` | cylinder, same radius, `v ↦ k v` |
| Cone, axis along `n` | cone, same radius at `v = 0`, `tan α' = tan α / k`, `v ↦ k v` |
| Marched curve on two exact surfaces | points mapped, `params` recomputed as chord length, `deviation` times `max(k, 1)`; edge ends: see below |

"Along `n`" means the image of the surface frame is orthonormal up to one
lateral and one axial factor, each test within `tol::ANGULAR`. A tilted
cylinder or cone is not exact for any `k ≠ 1`: the section by a plane normal
to `n` is kept by `L`, a circular cylinder of tilt `θ` has the section
`r × r / cos θ`, and the image tilt satisfies `tan θ' = tan θ / k`.

Edge ends on a marched curve: the parameter is mapped piecewise linearly over
the skeleton. At a skeleton point that is exact; inside a chord the refined
point is the foot in the plane normal to the chord, which an affinity does not
keep (the difference is of the order of the chord sag, far above
`tol::LINEAR`), so the image of the old end point is projected onto the new
curve within the neighbouring chords. A closed edge keeps a full period
(`t1 = t0 + L'`).

### Refusals

`ScaleError`:

- `Surface { face, what }`: along a direction (`k ≠ 1`), a cylinder or cone
  whose axis is not along `n` ("stays one only when scaled along its axis"),
  any sphere or torus ("only under uniform scaling"). Their images are
  elliptic cylinders and cones, spheroids and elliptic tori, which the kernel
  does not have; nothing is approximated.
- `Curve { edge, what }`: an intersection curve whose surfaces are refused
  (not reachable through a valid solid today, whose faces are refused first).
- `OutsideModel`: a vertex beyond `tol::MODEL_SIZE`.
- `InvalidResult(defects)`: the result fails `check_solid`, which is run on
  every result. This is how scaling below the tolerance is refused (edges
  shorter than `tol::LINEAR`, radii below it, a cone half angle reaching
  `π/2`). Tolerances themselves are global (`tol`) and are not scaled.

A factor of exactly 1 along a direction is a similarity and accepts every
surface.

### Accuracy

Uniform: rounding only, as for motions; scaling back by `1/k` restores the
vertices within 1e-9 in the tests. Along a direction: the conic principal
axes and the Gram–Schmidt frames are computed in closed form (rounding size);
a cylinder or cone axis within `tol::ANGULAR` of `n` is taken as along it,
the error is then below `ANGULAR · (k − 1) · size`.

Tests (`crates/kangal-kernel/src/base_tests/scale.rs`): every solid of the motion tests under
uniform factors 2.5, 0.4 and 1 (deep check, indices, normals, mesh volume
`k³ V`, classes kept, inverse), closed-form volumes of the primitives, a
rotated box along an oblique direction, a part with holes and cones along
their axes (exact volume `k V`, new half angle), ellipse edges of a cut
cylinder, conics with shifted parameters, a marched cylinder–cone body along
the axes (and a boolean on the result), mirrored then scaled bodies, and the
refusals.

**Wanted size.** Part Design's Scaling shows the length of the scaled body
where it stretches: along the plane's normal, or the longest of its sides
along X, Y and Z about a point (`commands/scaling_size.rs`, exact, from the
kernel's `extremum` over the faces). A size typed there sets the ratio.
Only the ratio is stored: the feature has no size of its own to hold when
the body changes, which would make it depend on what it scales.

## 8. The Scaling feature

Part Design's Scaling (`part_scaling`, in the transformations family of the
TRANSFORM group; `FeatureKind::Scaling(Scaling { reference, ratio })`) scales the in-work body's solid with `Solid::scaled` (§7):

- a point reference (a point, a vertex, a sketch point, an axis system's
  origin): `Scaling::uniform(p, ratio)`;
- a plane reference (a plane, a planar face, an axis system's plane):
  `Scaling::about_plane(plane, ratio)`, the plane fixed, distances along its
  normal multiplied.

`transformation::scaling_of` resolves the reference at the feature's place
like the other transformations (`SelFilter::ScalingReference`); a ratio that
is not a number greater than 0 is `err_scaling_ratio` (1 is allowed and
leaves the body as it is). `transformation::scale_body` keeps the face names
(the kernel keeps every index) and turns a refusal into words: a surface the
kernel cannot hold (`err_scaling_surface`, with the face named and the
kernel's reason), a body beyond the model space (`err_scaling_too_large`), a
result below the tolerances (`err_scaling_too_small`). So a body with
planar faces only, or with cylinders and cones along the normal, scales along
a plane; a tilted cylinder, a sphere or a torus does not (uniform scaling
takes them all). The dialog: the Reference box, Ratio, the note; the preview
is the scaled body drawn instead of the body, as for the other
transformations. Tests: `session_axis_system_and_scaling_tests.rs` (volume times `k³` and names
kept, a box and an axial cylinder along a normal, the tilted cylinder
refused, redefine and undo, about an axis system's origin).
