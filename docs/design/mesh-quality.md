# Mesh quality and mesh pictures

In `kangal-volmesh`. Works on any `kangal_field::Mesh`, whatever is solved on it. Mesher: [simulation-core.md](simulation-core.md).

| File | Holds |
|---|---|
| `quality.rs` | the measures of an element, `element_quality(mesh)` |
| `quality_shapes.rs` | the measures of bricks, wedges and pyramids |
| `quality_more.rs` | condition number, edges to volume, corner Jacobian, size jump, middle nodes |
| `quality_limits.rs` | `Measure`, `QualityLimits`: warning and error limits with their reasons |
| `quality_report.rs` | `quality_report(mesh, limits, n)`: histograms, shares, the n worst, the verdict |
| `mesh_view.rs` | `mesh_view(mesh, filter)`, colours, counts per face |

Elements are counted through the blocks; in block 0 the number is that of the
element and side sets. Meshes that are empty or broken are refused with
a named reason.

## Measures and default limits

A value at a limit is beyond it. Each `Limit` carries its reason as text.

| Measure | Definition | Warning | Error |
|---|---|---|---|
| Smallest dihedral angle | between two faces | 10° | 2° |
| Largest dihedral angle | | 165° | 175° |
| Aspect ratio | longest edge / (√24 · inscribed radius) | 10 | 50 |
| Shape | 12 (3V)^(2/3) / Σ l² | 0.2 | 0.05 |
| Scaled Jacobian | smallest det(dx/dξ) in the element / that of the straight element | 0.2 | 0.02, fatal |
| Volume | signed, curved sides included | none | 0, fatal |
| Edge ratio | longest / shortest | 10 | none |
| Condition number | \|T\| \|T⁻¹\| / 3, T the map from the regular tet | 3, told only | none |
| Edges to volume | √2 l³ / (12 V), l the root mean square of the edges | 3, told only | none |
| Corner Jacobian | 6 √2 V / the largest product of three edges at a corner (or 6 V) | 0.5, told only | none |
| Size jump | volume over that of a neighbour across a side, larger over smaller | 8, told only | none |
| Middle node offset | from the middle of its edge's corners / their distance | 0.15, told only | none |

Aspect ratio, shape and edge ratio are 1 for the regular tet. The angles,
aspect ratio, shape and edge ratio are those of the straight-sided corner tet;
curving is judged by the scaled Jacobian alone, which linear elements do not
have.

**Told only.** The last five have the usual good ranges of the open literature
(Stimpson and others, SAND2007-1751; the last two are rules of our own). An
element with a smallest angle of 19° is beyond them and still sound, so by
themselves they change no verdict and no count. A limit of one's own makes such
a measure count like the others (`Limit::judges`).

Known answers: the corner tet of a cube has 1.224745, 1.299038 and 0.707107;
an even triangle with its top at 0.1 has 3.920931, 4.494538 and 0.209020.

**Scaled Jacobian.** The determinant of a parabolic tet is a cubic. Looking at
corners, edge middles and face centres, as the mesher does while it curves, can
miss a fold between them. Here the Bernstein coefficients bound it from below
and the element is halved until bound and found value differ by less than 0.01.
The error limit is twice that, so a fold always counts as an error.

**Bricks, wedges and pyramids.** At each corner the three edges `e1 e2 e3` are held against those of the ideal shape, `w1 w2 w3`,
all 1 long (a cube, a prism of even triangles, a pyramid of even edges; its tip is left out):

| Measure | Definition, the worst corner counts |
|---|---|
| Scaled Jacobian | `det(e) / (|e1| |e2| |e3|)` over that of the ideal corner |
| Shape | `3 det(S)^(2/3) / |S|²`, `S` turns the ideal corner into this one |
| Aspect ratio | longest edge over least height, over that of the ideal corner |

A cube pushed over by its height has 0.707 and 0.75. The scaled Jacobian also falls to zero or less where the inside is turned
over though all corners are sound: the determinant of a brick is of degree 2 along each axis, 27 numbers bound it, and the brick
is cut into eight until bound and value agree to a hundredth. With middle nodes it is multiplied by the least share the bent
element keeps of the straight one's determinant, at its nodes and points. The limits are those of the tetrahedra. A thin layer
passes the warning of the aspect ratio at 1:10, which is no fault there.

## Verdict

1. One element beyond a *fatal* error limit: not usable. Its equations are
   wrong.
2. More than 1 % of the elements beyond any error limit: not usable. Fewer:
   usable with care, not next to them.
3. More than 5 % beyond any warning limit: usable with care.
4. Else good.

The reason is one sentence with count, share, measure and limit. Limits and
shares can be changed.

The worst elements are ranked over all measures by their distance to the
limits (1 at the warning, 2 at the error, fatal errors first), or by the value
of one measure. The nearest face is the side set closest to the element's
centre; `touches` says whether the element has a side on it.

## Own limits

Mesh Quality shows the limits of the measure it colours by. A changed limit
judges the mesh anew at once: counts, verdict, worst elements, colours and
"only doubtful". A limit past the other one takes it along. OK keeps them in
the analysis (`Analysis::mesh_limits`), for all its meshes: only the measures
that were changed, so the others follow the program. The verdict, Solution
Quality and the report are by them, and say so. Usual limits takes them back.

## Picture

`MeshView` lists faces and edges of the shown elements by node number, so the
window can place them on the mesh or on a displaced shape. A face is shown if
exactly one shown element owns it; `inner` marks those a cut or a filter laid
open. Parabolic faces and edges carry their middle nodes:
`ViewFace::triangles` gives four triangles, `ViewEdge::points` the parabola.

`ViewFilter` has a plane, which keeps whole elements on the side of its normal
(`crossing`: also those it passes through), and marks per element, for example
`elements_graded` for the bad ones only.

`colour_by_measure` gives value, grade and place on the strip for each face.
The strip is the histogram's scale. It is fixed but for the volume, so two
meshes can be compared and one bad element does not flatten the colours.
