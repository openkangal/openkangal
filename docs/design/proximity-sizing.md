# Proximity sizing and thickness

`crates/kangal-volmesh`: `thickness.rs` measures, `proximity.rs` turns the
measurements into sizes. Tests: `tests/proximity.rs`.

## Measuring

`thickness_report(&Solid, spacing) -> ThicknessReport { smallest_wall,
smallest_gap, pairs, sharp_edges }`. A `Thickness` has its value, the two end
points and the two faces, so a window can draw and list it.

- A ray leaves a point of a face along the exact normal: inwards for a wall,
  outwards for a gap. The nearest crossing (bounding tree over the triangles
  of the tessellation, triangles grown by 1e-9 so that no ray slips through a
  common side) names the opposite face. It counts only when it is within 40°
  of parallel; a neighbour behind a corner ends the ray without a result.
- On curved faces the start and the crossing are moved to the exact surfaces
  (Newton on the distance along the ray), so the value does not carry the
  error of the triangles, also when a wall is thinner than that error.
- Each triangle is measured at its centre and just inside its corners, and
  halved while it is longer than the spacing or its values differ by more
  than a quarter. Every face is measured, whatever its size.
- Of a triangle smaller than the sizes tell apart the centre is enough. On a
  free-form face a closest point is a search over all of it, so the triangles
  themselves are measured, and the exact faces only where the triangles are off
  by more than 2 % of the thickness. The report follows its thinnest places down
  on the exact faces. The triangles are spread over the threads; the result does
  not depend on their number (`thickness_walk.rs`).
- `smallest_wall` follows only the twelve thinnest pairs of faces; the proposed
  sizes of an analysis ask it.
- The report then follows the smallest value of each pair of faces down to
  its local minimum on the exact surfaces, inside the two faces.
- Faces that meet in an edge or a point at less than 40° have a thickness
  that runs out to zero. Such a pair is left out of `pairs`; its edge is
  listed in `sharp_edges` with the angle (material or groove).

Limits: a ray finds faces that face each other. The shortest way between two
edges, or between an edge and a face, is not measured. A pair that touches in
one sharp point is left out of `pairs` as a whole.

## Sizing

`MeshOptions::elements_across = Some(n)`; `None` (the default) ignores the
thickness. "Elements across" is the smallest number of element edges on a way
from one face to the other.

- Wall of thickness t: size `t / 2(n-1)` (n = 1: `t`). Refinement allows edges
  up to 1.3 (skin) or 1.6 (inside) times the size, so `n - 1` edges cannot
  span the wall. The usual count is therefore somewhat above n. The sliver
  pass after refinement moves nodes without looking at the thickness.
- Gap of width g: size `g / n` on both faces.
- Each thin piece is a source on its own face, on the opposite face and in
  layers between them, spaced so that the size grows by a tenth at most.
  Pieces of equal thickness are joined first. Elsewhere the growth rate of
  the size field smooths the sizes.
- A wall or gap that already holds n elements gives no source: the mesh of a
  chunky part does not change at all.
- `min_size` is respected. Edges up to twice `min_size` are never split, so
  the number that fits is `1 + floor(t / 2f)` with `f = 2 min_size / 1.3`.
- Towards a sharp edge sizes stop at a tenth of the global size.

`VolumeMesh::proximity` holds the thinnest wall or gap that mattered and
`unmet`: for each pair of faces where n does not fit the thinnest place, the
wanted and the expected number, and whether it is a sharp edge.
