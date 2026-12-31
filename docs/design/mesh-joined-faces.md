# Faces joined for the mesh only

A part has slivers, short edges, thin covers and fillets that run out, from its own
features or from an import. The mesh has to follow each of them, with tiny elements or
with none at all. Here some faces and edges are one for the mesh; the part keeps them.

Code: `kangal-volmesh/src/joined/` (what is joined, the limits, what goes),
`leave_out.rs` (drawing together), `led_over.rs` (the skin beside a joined place),
`skin_before.rs`, `kangal-cmd-analysis/src/joined_faces.rs` (from the
settings to the mesher), `commands/{join_rows,join_there,mesh_details}.rs` (the window).

## How it works

No second topology is kept. The first skin has every edge and face of the part; what is
joined is drawn together in it as small details are
([mesh-sizing.md](mesh-sizing.md), "Small details"), with a limit of its own at every
place. Everything after it (sizes, volume, recovery, sets) stays as it is. The limits
are parts of the element size there:

| What | Goes below | Only where |
|---|---|---|
| Joined by hand | 1 | it bends by less than a quarter circle and a little across; a bore is never closed |
| Sliver, by the rule | 0.5 | the surface goes on smoothly (10 degrees) over a long side, and bends less than 20 degrees across |
| Short edge, by the rule | 0.3 | it is not the end of a strip that stays, such as a chamfer |
| Thin end, by the rule | 0.25 | two sides of the face meet at less than 15 degrees |

A sliver goes over its smooth sides only: a corner between sharp ones, as at the root of
a fin, stays where it is. By the rule no triangle beside turns by more than 20 degrees. A place can have a length
of its own instead, or keep every detail; that wins over the rule and the hand.

The faces are made Delaunay first. The first triangles of a strip are a fan from one
corner, and across a fan its two sides never see each other: only the short ends would go,
and the strip would stay as two needles. Where nothing goes in the end, the skin from before the
search is taken again (`skin_before.rs`): a part without slivers has the very mesh it has
without the rule.

How a face that goes is bent asks for no small elements. A face that is joined by hand and
is not flush changes the volume: that part is left out when the skin is held to the volume
of the part, and the notes say it from 0.1 % on.

**What stays.** The faces of each restraint, load and connection of all studies on the mesh
are given to the mesher. An edge between faces with unlike conditions is the rim of a
load: nothing moves off it, and a vertex slides along it only where it runs straight on.
So a load acts on the area it was put on. A face that goes has the same conditions as
what takes its place; its set is there with nothing in it. An edge or corner that is held
keeps every detail beside it. So do edges with a number of elements, faces with thin
layers beside others, and the two cuts of a sector. The mesh therefore depends on what the
loads stand on, and its stamp has it, only when something is joined.

**Edges with a gap.** On an import an edge may lie beside its faces by `Edge::gap`. A chord
from such an edge never comes closer to the surface than that, and counted as sag it would
be split until the smallest size. So the gap does not count as sag. Nor is the skin made finer to hold the
volume when the sag there is cannot account for what is off: the rest is due to the gaps. An edge shorter than two gaps means
nothing and is drawn together without being asked for.

**Beside a joined place.** A corner that was moved lies beside the curves and faces of its
neighbours, by up to the width of what went. A piece from it that is split on the exact
curve would never get shorter than that: the new point jumps back to the curve, the piece still
has a point too near, and it is split again, without end. So the skin is led over
(`led_over.rs`): a new point keeps its share of the distance, on a face until four times
the distance away. The middle nodes, the search for crossings and the improvement use the
same places. Where nothing was drawn together nothing is moved.

## In the window

- **Join Faces for the Mesh** (`ana_join_faces`): faces and edges, and what happens there:
  joined, a length of their own, every detail kept. An item below the mesh in the tree.
- **Mesh**, More: Join slivers and short edges (the rule); What is left out. The button
  makes the first skin, draws it together and stops: what it names is what the mesh will
  not have. The places are red on the part, and the shortest edge that stays is told.
- **Make Mesh**, when it fails: Join these faces and try again; Join slivers and try again.

Meshes of walls and plies refuse joined faces; a mesh with the room around the bodies and
one for waves say in their notes that nothing was joined.

## Everyday parts

`kangal-volmesh/tests/everyday.rs` meshes seventeen parts (brackets, shafts, covers, a free-form top, a heat
sink, a cup with a bore near its rim, a round that runs out, a bore 0.05 mm from a side,
a bladed wheel) at five sizes without and with the rule, and prints how many are refused
and where. It is long and only run by name. One run (at
most 160 MB):

- 83 of 85 meshes are made, all within 0.3 % of the volume. Refused, with the place, is the
  bladed wheel at 10 and 15: its fillets of 0.8 and blades of 0.7 are far below the smallest
  size there (an eighth). From 8 down it is meshed.
- With the rule each of the 83 has the same number of elements, angle and volume, in the
  same time: none of these parts has a sliver between smooth faces, and the rule finds none.

What the rule gains shows on a plate 60 by 40 by 20 whose top is cut by a strip of 1, at 5:
4248 elements instead of 7789, and the largest movement under a load within 1 % of the plate
that is not cut (`tests/joined.rs`). A chamfer of 0.5 joined by hand: 4592 instead of 8233,
and 0.05 % of the volume. The rule is off unless asked for.

## Not built

Between two wide faces joined by hand the elements still end at the common edge. An edge
cannot be split, and no point be put on a face, for the mesh.
