# Mesh sizing

How `kangal-volmesh` decides how large the elements are. The mesher itself is
described in [simulation-core.md](simulation-core.md).

## Options (`MeshOptions`)

| Field | Meaning |
|---|---|
| `size` | global element size |
| `max_size` | largest size; above `size` only the inside grows up to it (the skin keeps `size`), below `size` it takes its place |
| `min_size` | smallest size curvature may ask for; default `size / 50` |
| `growth` | sizes grow by `growth - 1` per unit of distance from a finer place; at least 1 |
| `per_circle` | elements around a full circle, at least 3; replaces `max_turn` |
| `sag` | largest distance of a chord from its curve or surface |
| `local_sizes`, `edge_sizes`, `vertex_sizes` | a size on a face, an edge, at a vertex (held over the first element) |
| `influences` | a sphere, box or cylinder in space with a size inside it |
| `bodies` | other bodies with a size inside, and so far beyond it (`body_sizes.rs`) |
| `points` | a size at a point, held within a radius (may be 0); made for error estimates, so any number |
| `divisions` | a number of pieces on an edge, with a `Bias`: longest piece over shortest, short pieces at the start, the end, both ends or the middle, in geometric progression |
| `leave_out` | edges and faces of the part smaller than this are left out ("Small details") |
| `layers` | thin layers along faces ([mesh-layers.md](mesh-layers.md)) |

Wrong ids, sizes that are not positive, a smallest size above the largest,
skewed axes and too few divisions to follow a curve are refused with
`MeshError::BadInput`, which names the control.

## When several controls meet

1. **Divided edge.** The count and bias hold on that edge against every size.
   Neither the skin nor the refinement of the volume splits its pieces, so
   elements beside it may be larger than another control asks for. Only the
   boundary recovery may split a piece, because a closed mesh comes first;
   `VolumeMesh::pieces_on_edges` tells the number in the finished mesh.
2. **Controls** (faces, edges, vertices, regions, points, pieces of divided
   edges): the finest wins, whatever its kind or order in the list.
3. **Automatic sizes** (global size, curvature, sag): the finest wins. A
   control only refines them; one that is coarser than them does nothing.
4. The one thing that coarsens is a divided edge with pieces longer than the
   automatic size. It raises that size around itself, falling by at least 1
   per unit of distance, so the rest of the part keeps its size.
5. `max_size` holds everywhere except on a divided edge. `min_size` limits
   curvature only: a control below it keeps its own size. A face
   size below four times `min_size` also lets curvature go down to a quarter
   of that face size; the other controls do not.
6. The same edge divided twice: the larger count, then the later entry.

A size in **another body** holds where the winding number of the body's triangles
is above one half, and grows with the distance to the nearest of them. The body
may be one that is not analysed: it only says where. A stamp of the mesh knows
its triangles by their print, so a moved body asks for a new mesh; one that is
gone stops the study with the name of the size. The cells of a flow do not take
it, and the flow says so.

Around controls that may be small (all but faces) sizes grow by at most 0.75
per unit of distance, also when `growth` asks for more. Otherwise a large
element would not notice a small sphere inside it.

## What a size means in the mesh

A size is a target. Edges get `round(length / size)` pieces, summed along the
curve; skin edges longer than 1.3 sizes are split; elements with a
circumradius above 0.8 sizes are refined. A piece of an edge may be halved
when the volume next to it needs that, except on divided edges.

## Small details

A chamfer of 0.05 mm on a part meshed with 5 mm needs thousands of elements
and is where most failures start. With `leave_out` the edges of the first
skin that are shorter are drawn together into one of their ends, the shortest
first, only where the skin stays closed and no triangle beside turns over
(Dey et al. 1999). A tiny face becomes a line, a tiny edge a point. The part
is not changed and the rest of the mesh lies on its exact faces. The notes
name how many faces are gone and the first of them. Along a thin strip
the points of the two sides are first brought across from each other. Where
nothing is left out in the end, the mesh is the one without that search. A face that is gone has
no elements: a load on it is refused by name.

When every other way to a mesh has failed, the mesher tries this by itself
with 0.02, 0.08 and 0.2 of the element size there, before it makes the whole
mesh much finer, and the first note says so.

Faces can also be joined for the mesh, by hand or by a rule, with a limit of their own at
every place: [mesh-joined-faces.md](mesh-joined-faces.md).

## Bent faces

The curvature of a face is worked out on the triangles it is shown with: at
their middles where the closest point of the surface is a formula. On a
free-form surface that point is a search over the whole surface, and a wheel
with blades has hundreds of thousands of triangles. There the curvature is
taken from places the surface keeps for its searches, some in every span: a
triangle has that of the nearest one, and each is worked out at most once
(`bends.rs`). Between two places the size can therefore be off by what the
curvature changes over half their distance.

## How many elements

`estimate` tells the number before a mesh is made: the integral of 1/h³ over
the volume, summed as columns from the skin inwards, each half as long as the
material is thick there, times a constant of the mesher. `tests/estimate.rs`
compares it with finished meshes. `face_sizes` reads the mean size on faces
from the same field; two bodies that touch get the smaller one on both sides
(`kangal_analysis::match_sizes`).

The estimate never asks the exact faces. There are some thousand columns
whatever the number of triangles: small ones share a column, large ones are
cut. The size elements across a wall ask for follows from the length of the
column, and holds for the columns beside it as well: one that goes into a plate
from its narrow side sees no wall itself. Gaps are not looked at. `estimate_in_detail` counts the work.

On a part with blades it still takes seconds. The Mesh dialog counts in `sync`, so
the window does it beside itself like a preview (long-operations.md, "Previews"): the row
says "counting...", the next value stops the count, and OK does not wait for it.

A coarse skin of a round part is made finer until it holds the volume
(mesher-robustness.md, "Thin curved walls"). The estimate foresees it
(`hold_volume::foresee`): between a face and a chord as long as an element lies
two thirds of the height `k h²/8` over its area, added where the face is hollow
and taken away where it is round. The smaller sag follows by the rule of the
mesher.

## Files

- `estimate.rs`, `leave_out.rs`, `layers.rs`, `layers_fill.rs`: see above.
- `controls.rs`: types, checks, the sources each control gives.
- `body_sizes.rs`: sizes in other bodies.
- `divisions.rs`: bias, points on a divided edge, counting pieces.
- `sizing.rs`: all sources of a solid; `bends.rs`: the curvature of faces.
- `size.rs`: the field that combines the three groups of sources.
- `sources.rs`: shapes with distances, and a tree of boxes that finds the
  smallest value at a point. A bucket grid does not serve: with cells as large
  as the mean reach of the sources a cell holds most of them.

## Tests

`tests/sizing.rs` measures finished meshes: lengths on a sized edge and at a
vertex, mean lengths in the three regions, elements around points, growth
between neighbours, piece lengths for each bias, circles, largest and smallest
size, and a bracket with every control at once. Unit tests compare the tree
with the plain minimum and the piece lengths with hand calculation.
