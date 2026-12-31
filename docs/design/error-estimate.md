# Error estimate and convergence

Code: `crates/kangal-fe/src/error/`. The refinement of the studies uses it
(`crates/kangal-analysis/src/refine.rs`).

## What it answers

How wrong is a solution (percent, and where), which element sizes reach a
wanted error, and does a watched value settle or does it have no limit. It
knows no physics: a **flux** (stress, heat flux) is sampled in the elements,
and a **dual** gives the energy density it carries.

## Error

1. The raw flux is sampled where the elements are most accurate: the centroid
   of a Tet4, four Gauss points of a Tet10 (`flux.rs`).
2. Around each corner node a linear (Tet4) or quadratic (Tet10) polynomial is
   fitted to the samples of the elements that share it (patch recovery after
   Zienkiewicz and Zhu, `recover.rs`). Samples at the rim weigh a fifth. A
   patch takes in up to two more layers of elements until half of a sample's
   random error, or less, is left; this is what makes nodes on the skin good.
   Mid-edge nodes take the mean of the two end fits.
3. A patch stays in one material region. A node on a border has one value per
   region, so a true jump is no error.
4. The error of an element is the energy norm of recovered minus raw flux
   (positive 14-point rule, degree 5). Percent is error over
   `sqrt(norm^2 + error^2)`.

Measured on a cube with a harmonic exact solution and an irregular mesh (nodal
error is over all stress components):

| Mesh | Estimated / true error | Nodal error, recovered / averaged |
|---|---|---|
| Tet4, 6 cells per side | 0.98 | 0.74 |
| Tet10, 3 cells | 1.01 | 0.43 |
| Tet10, 4 cells | 0.99 | 0.33 |

At a sharp inner corner the estimate is too large, by about 1.1 (Tet4) and
1.5 (Tet10): the safe side. The recovered flux also flattens the peak there,
so the *watched* peak comes from `average_flux`, the plain average.

## Other shapes

Bricks, wedges and pyramids (`averaged.rs`): the stress of an element, as it is at its nodes, against the mean of all elements
there (Zienkiewicz and Zhu 1987), over the same energy norm. It needs no patches and takes any mixture of shapes. At a free face
all elements err to the same side, so it sees less there than the recovery above: a hint, not the measure. No sizes are planned
from it.

## Sizes

`plan_sizes`: with the new size `r h`, an element adds `e^2 r^(2p)` to the
squared error and becomes `r^-3` elements. The fewest elements for a total
error have `r = c e^(-2/(2p+3))`; `c` is found by bisection with the limits in
force (smallest and largest size, factor 0.25 to 2 per step). Elements stuck at
their smallest size are then left out of the sum, so one singular corner does
not refine the whole part. Sizes grow by `growth - 1` per unit of distance, as
in the mesher. A source `(point, size, radius)` is dropped when a neighbour
implies it by growth. `expected_percent` says whether the limits allow the
target.

## Convergence

`converge` takes closures for solve, estimate and remesh, and stops at the
target, the step limit, the node limit (before solving), no progress, Cancel
or a failure. Finished steps are always kept. At least three steps are made
by default, because fewer cannot show an endless value.

The watched value is judged with `v = v0 + C h^p` through the last three steps
whose sizes differ by 12 % or more. `h` is the element size at the place, or
`nodes^(-1/3)`.

| Found | Said |
|---|---|
| order below 0.25, and growth faster than `h^-0.1` | grows without limit, with the place; no extrapolated value |
| last change within the tolerance | settled |
| order 0.5 or more | extrapolated value; uncertainty 1.25 times the rest, 3 times for an order below 1 or above 4 |
| value turns back | last value, uncertainty = the range of the three |

`Outcome::converged` needs both the target error and a settled value. The
overall error falls at a sharp corner too, so it alone proves nothing about a
peak stress. `causes_at` names what is at the place: a sharp inner corner
(angle from curved faces, so a round hole is none), the border of a support, or
of two materials at the surface.

`skin_edges` gives every edge of a skin of triangles with the angle of the material
around it, for whoever has only the skin. `judge_peak` judges the value at one place on
meshes made finer only there; both serve [solution-quality.md](solution-quality.md).

## Shapes and states

`kangal-analysis/src/structure/errors.rs`.

**A way to vibrate or to buckle** has no size of its own, so of several shapes
each counts by the part of its own energy that is wrong:
`e^2 = sum_i e_i^2 / (|u_i|^2 + e_i^2)` for each element (`finer::together`). A
Rayleigh quotient is stationary at its shape: with a shape that is wrong by the
part `h` in the energy norm the square of a frequency is off by `h^2`, the
frequency by `h^2 / 2`, a load factor by `h^2`, always upwards on a mesh that
follows the part. Of many shapes 20 are judged, spread evenly with the first and
the last.

**A state in which metal flows** is judged by its strain, measured with the
stiffness before it yields: where the material flows the stress hardly changes
from element to element while the strain does. With large displacements it is
the Green strain, which a turn leaves at zero. The free strain of the
temperatures goes off, times the factor of the loads. Poisson's ratio counts as
0.45 at most: for rubber the change of volume would hide all else.

**Moments of one course** are added by their energy (`together` without
`alike`): one in which nothing flows any more says nothing about the mesh.

## Limits

- One block of Tet4 or Tet10. Corners where faces only touch along an edge are
  not looked at.
- A stress concentration on very coarse meshes can rise like an endless one
  for three steps; a further step clears it.
- Weak singularities (slower than `h^-0.1`) are not called endless.
- Thermal strain: give `gradient_flux` a law that takes it off.
