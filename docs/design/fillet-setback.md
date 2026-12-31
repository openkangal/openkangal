# Design note: corners of fillets, setbacks and mitres

Where filleted edges meet, the rolling ball turns from one edge to the next
only when all of them have one radius and one convexity: then the corner is a
sphere (`fillet_with`). In every other case the corner is a hole between the
ends of the fillets, closed with a patch.

## 1. Data

`FilletOptions.own` gives edges a radius (or chord width) of their own;
`FilletOptions.corners` holds the kind of corner, the common setback (0:
proposed) and setbacks of single edge ends (`doc/fillet_corners.rs`). All are
optional fields. A setback of its own names the edge and the picked spot on it: it
belongs to the end of the edge nearest to that spot. Parameters:
`EdgeSize.<n>`, `EdgeSetback.<n>` and `Setback`.

## 2. Where a fillet ends before a corner

`shaped/setback.rs` looks at every vertex where tracks meet.

- **Patch.** Each fillet ends at a section a *setback* before the vertex,
  measured along its edge. The least setback is where its contact line
  crosses the contact line of the neighbouring fillet on the face they share.
  The proposal is the least one plus half the widest contact distance, scaled
  down where an edge is too short for a setback at both ends. A given one
  below the least is refused with the vertex, the edge and the least value.
- **Mitre** (`shaped/mitre.rs`). Two filleted edges and a sharp one at a
  vertex of three edges need no patch: both fillets run on to the plane
  between them and meet there in one edge.

- **By the balls** (§3a). Three straight fillets between planes, all raised or
  all hollow, that balls can close themselves end at the least setback.

`CornerKind::Automatic` keeps the sphere where the ball can turn and takes a
patch elsewhere; `Tangent` and `Curvature` always lay a patch.

## 3. The patch

`shaped/corner.rs` draws the hole: a section at the end of every fillet, and
on every face shared by two fillets a cubic tangent to both contact lines
(projected onto a curved face). With `n` edges it has `2n` sides.
`gsd_surface/fill_corner.rs` fills it: one patch for four sides, otherwise
one per side meeting in the middle, each tangent (or curvature continuous) to
the fillet or face beside it and to the next patch. The patches are of
degree five and their net is refined until the angle along the borders is
below 2e-5 rad. A corner drawn out far along one edge, or held to the
curvature, can stay above that (up to 5e-4 rad in the tests); above 2e-3 rad
it is refused. The whole solid then passes the same checks as any other
fillet.

## 3a. Corners the balls close

A patch between setbacks takes more than the largest ball of the corner would:
right where a soft corner is asked for, wrong where only radii are given. So
with *Automatic*, circular sections and no setback `shaped/rolled.rs` closes
these corners by the balls (`l`, `m`, `s`: the radii from large to small):

| Corner | What closes it |
|---|---|
| `l = m = s`, any three planes | the sphere |
| `l > m >= s`, any three planes | the large fillet runs through; a ball goes round it from one of the others to the other, its radius a smooth step (no slope, no bend at both ends) from `m` to `s`. Its sections touch the face and the large fillet. Exact where the large one is square to the face: a rational surface of degree 7 x 2, a torus for `m = s`; else fitted to 1e-9 mm |
| `l = m > s`, the small one square to the face the two others share | the two large ones meet in a crease; the small ball rolls down it until the crease has run out on that face. Its contacts are quarters of ellipses, its surface a tube about a quarter ellipse, fitted to 1e-9 mm |

The third row is also what a fillet between two larger earlier rounds gives
(`onto_larger.rs`). The result always lies between the corners of the largest
and of the smallest ball. Every other corner (two large fillets and a small one that leans over
the face they share, curved faces, sections that are not circular) takes the
patch of §3 and so loses more than its balls would take.

## 4. Dialog

Under More: **Corners** (Automatic / Tangent patch / Curvature continuous
patch), **Setback** (0: proposed), the box **Edges with their own radius** with a row per
edge, and the box **Edges with their own setback** with a row per picked edge
end. The Variable Radius Fillet has the same rows.
