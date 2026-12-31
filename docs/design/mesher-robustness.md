# Mesher: speed and robustness

Adds to the "kangal-volmesh" part of [simulation-core.md](simulation-core.md).

## Places on a surface

While the skin is made, every flip asks for the normals at four vertices and
every look at an edge for the place beside its middle. On a free-form surface
each is a search over the whole surface. `feet.rs` keeps the answers by the
coordinates of the points. The place beside the middle of an edge is looked
for from those of its two ends, and over the whole surface only when nothing
lies there within a quarter of the edge. A point that lies on the surface is looked for
from the last one found on that face: at no distance no other place can be nearer.

Cancel is asked for in every stage; work of the kernel (triangles of faces,
walls and gaps) is left through its own check (`stop.rs`).

## Improvement by a work list

`improve.rs` drives, `smooth.rs` moves vertices, `flips.rs` changes
connections, `shape.rs` measures.

- **Measure.** The square of the sine of the worst dihedral angle. It orders
  tets like `min(smallest, 180° - largest)` and needs four cross products, no
  arc cosine.
- **Work list.** A tet is looked at when it is bad (30° for smoothing, 40°
  for flips) and something around it changed since the last round. Rounds end
  when nothing changes, at the latest after twelve.
- **Order in a round.** Centre of the neighbours; flips; pattern search on
  stars that are still bad; peeling. Candidates are tried on the worst tet
  first and dropped at the first tet that is no better.
- **Flips.** Edge removal for rings up to seven tets by dynamic programming
  (Klincsek 1980; Shewchuk 2002) and the 2-3 flip.
- **Peeling.** A sliver with two triangles on one curved face leaves the mesh;
  the skin takes the other diagonal. Such a sliver cannot be moved or flipped
  away, because its corners and skin edges are fixed to the face.
- Vertices on B-rep edges slide on the curve between their neighbours, those on
  faces in the tangent plane, projected back. No skin triangle turns by more
  than 45°.

Every accepted step raises the worst shape of the tets it changes by at least a
thousandth, so the smallest angle cannot fall and the work ends.

## A mesh that grows without end

Each loop has a bound of its own, but those of the largest number of nodes are in the
millions: a fault that splits one corner for ever takes some gigabytes before it is told.
So the mesh is held against what its sizes ask for (`growth.rs`): the area of the skin over
the square of the size and the volume over its cube, counted on the mesh as it is, anew
each time it has grown by half. A mesh ends at less than twice that. At twenty times it
is stopped with the place where the last point was put, and the other ways are tried.
Surface meshes for shells have the same guard. A mesh of bodies with the room around them is
held against the points its sizes put there before the first repair.

## Every loop has an end, every step a second way

| Step | Bound | Second way |
|---|---|---|
| Walk to a point | 4 × tets + 1000 steps | every tet is looked at |
| Cavity | grows by one tet a time | only the tets that hold the point (1, 2 or a ring): always valid, no vertex lost |
| Recovery | 40 × pieces + 100 000 steps; a piece not below 1e-6 of the size | "Other ways" below |
| Refinement | ten times the vertices the sizes ask for, plus thirty times the skin's | shape is no reason to split any more; boundary pieces only down to the size |
| Any growth of the skin or the mesh | 20 × the points the sizes ask for + 30 × those the skin began with + 20 000 | the failure names the place; "Other ways" |
| Acute places | tets whose shortest edge spans a wedge or corner below 50° are not split for shape (`sharp.rs`) | improvement |
| Improvement | twelve rounds, a minimum gain | an element flatter than 0.05° refuses the mesh |
| Parabolic nodes | four pulls each, then straight | inside nodes give way first |

The finer attempt also puts more elements around a circle; without that it
changed nothing where only the bend decides the size.

**Narrow bores.** A flip of skin triangles is judged by the normals at the
corners, which lie on the surface. The middle of a chord across a bore is on its
axis, where a normal means nothing: judged there, flips closed a pin hole across
a shaft with triangles from wall to wall, without end. The first skin is made
with at most 16 pieces around a circle; it is only a start, and a finer one than
the smallest size left needles at the edges.

After refinement `check_boundary` proves that the skin is exactly the boundary
of the inside tets. After improvement `check_sides` proves it again: vertices that
moved over a very coarse skin can fold it, and the part is then meshed finer.

What was done differently is said in `MeshStats::notes` (finer sizes, shape
given up, nodes beside the exact geometry); it is empty when all went as asked.

## The first skin

The skin starts from the kernel's triangles of each face through the points of
its edges. The kernel splits triangles until they lie as near to the surface
as a picture asks for. Between two points of an edge that is out of reach: the
chord stays where it is. Triangles on such a chord, split towards it each
time half as far away, would put points within a millionth of the edge after some
rounds. Around the noses of blades, where the edges across a root fillet have two
chords, the recovery would then fold the skin ("a piece shrank ...").

So in `kangal-geom`, `trim/coarse.rs`, what touches the boundary may be as far off the
surface as the chords there, and a triangle on a coarse chord is not split for
its lean. Where the edges are as fine as the tolerance, as in every picture,
nothing changes. `refine_skin` makes the triangles as fine as the sizes ask.

## Points beside curved edges

A piece of an edge is a chord. Where the curve bulges into a face (the edge
of a hole), a point put between chord and curve lies in the hole once the
piece is split on the exact curve: the triangles there turn over, and the
recovery splits them until the pieces are nothing ("a piece shrank ...").
Rims of thin walls with coarse elements would fail this way. So before a point is
put on a face, the pieces around it whose bulge would hold it are split
(`bulge.rs`; Ruppert 1995 does so with every piece a point comes close to).

## Thin curved walls

The chords of the two sides of a thin curved wall can cut through each other
when the elements are large. `crossings.rs` finds crossing skin triangles and
splits them where they are farthest from the exact faces, until none cross.
If they still cross, the failure names both faces at once, before the long
recovery.

Chords that do not cross can still cut a thin wall away or fill the room
beside it: a cup with a wall of 0.8 mm at size 20 can come out with 1.4 times
its volume. `hold_volume.rs` makes the sag smaller until
the volume of the skin is within 2 % of the part. What chords cut away goes
with their sag, so the next one is worked out from the largest there is, and is
at most half of it.

On a thin wall what the outer chords cut away and what the inner ones add make
up for each other, until the middle nodes of one side alone are on the exact
face. So the volume below each face is compared as well, by itself: together
they may be 4 % off.

## The skin and the sizes

The skin and the inside must be made for the same sizes. Where the skin is
split finer than the size field says, thin strips meet large elements: slivers
that nothing removes, and middle nodes pulled back onto the chords. Two places
need care:

- *Rounding.* An edge gets the nearest whole number of pieces. Where the sag
  decides, 20.3 would become 20, each a trace over the sag, and each would then be
  split: 40 around instead of 21. Such an edge gets one piece more
  (`edge_points.rs`).
- *The volume.* The smaller sag of `hold_volume.rs` goes into the size field as
  well as into the skin, and the skin is begun again from there.

## Other ways

`tries.rs`. A failure has a place and the element size there. The next try has
elements of 0.4 of that size within one and a half elements around it, growing
out as from any local size; the rest of the part stays as asked for. Up to
eight times, at one place down to 1/128 of the size. This serves above all walls
that are thin against the elements. Then small details are left out at the sizes
asked for (0.02, 0.08 of an element), and last everything is tried at 0.8 and
0.5 of the size: that costs most.

All tries after the second have one limit together (`work.rs`): eight times the
work before them. The second has none: the first may have failed at once. Work is counted where the mesher asks for Cancel, not by a
clock, so a busy computer makes the same mesh. At the limit the first failure
is told, with how many ways were tried after it.

`MeshOptions::tell` is told at every stage by its name (`MeshStage`: skin, inside, sizes,
shapes, check), its place among the five and how many tries failed before. Nobody knows how
many tries follow, so from the second on there is no bar (long-operations.md, "What is known
and what is not").

Where all of them fail and a mesh is wanted in any case, a rough one follows, outside
this limit: [mesh-in-any-case.md](mesh-in-any-case.md).

The first note of the mesh says which way it was and why. Layers that cannot
be made are refused without another try: the mesh itself was there.

## The same input, the same mesh

No random jitter: ties are decided by the exact predicates and vertex ids. The
walk's generator starts from a fixed value for every mesh, maps use a hasher
without a seed (`hash.rs`), lists are sorted before use. The first round of skin
flips still follows the order of a map, which may differ between 32 and 64 bit
builds.

## Parabolic elements

`untangle.rs`. An element whose scaled Jacobian is below 0.3 lets its inside
mid-side nodes move first (the geometry stays exact); below 0.1 the curved node
that helps most is pulled halfway to its chord, and only elements around it are
looked at again.

The measure is a bound over the whole element (the coefficients of the Jacobian as a
polynomial), not its value at the corners and Gauss points: an element can be folded
between those, and the solver then finds it. `output.rs` asks once more at the end, and a
mesh with a folded element is refused with its place, so that the other ways are tried.

## Bladed wheels

Thin blades with root fillets on a hub (`tests/wheels.rs`) showed four faults, none of
them of wheels alone:

- *Flips that ended too early.* The first skin was made Delaunay with at most 10 000 looks
  at edges. A large skin kept long edges across flat faces, one of them a thousandth
  beside the bore; its middle was put there and the recovery split the edge of the bore
  for ever ("a piece shrank ..."). The bound goes with the number of edges now.
- *Two faces in common.* When a sliver is taken off the skin, it and the tet that comes to
  lie on it can share two faces. The face of a neighbour that leads back was looked for by
  the tet alone and could be the other one. The links were then wrong, and the tets
  "around" a vertex were all those of the mesh: seconds for each such vertex.
  `Delaunay::back` compares the corners as well.
- *Folds between the points looked at*: "Parabolic elements" above.
- *No second way.* A first try that failed early left the second too little work to
  finish. The limit begins with the third.

## Failures

`MeshError::At(Failure)` holds the stage, the reason, faces, edges, their names
and a point; `MeshError::failure()` gives it to a window that wants to show it.

## Measured

The development build, one thread, from `tests/machine_parts.rs::timing_table`.

| Part (size) | Tets | Improvement, s | Dihedral angles |
|---|---|---|---|
| Box 100×10×10 (2.5) | 7 429 | 0.15 | 30.0..146.2° |
| Bracket (4) | 8 338 | 0.16 | 30.0..147.2° |
| Bracket (3) | 14 430 | 0.34 | 30.0..149.9° |
| Bracket (2) | 42 809 | 0.51 | 30.0..149.7° |
| Shaft (3) | 21 586 | 0.38 | 29.4..150.0° |

The ten parts of `tests/common/machine_parts.rs` mesh at a usual size and at
half of it with angles from 27.8° to 151.5° and volumes within 3e-5 of the
part.

### Real parts

Parts with many features, at 2, 1 and 0.6 times the size the Mesh dialog
proposes (`kangal-cmd-analysis/tests/real_parts.rs`, `PART` and `SIZE` choose
some). Times are from a busy machine and compare only roughly.

| Part, size | Result |
|---|---|
| Flanged tee ×0.6 | 31 000 elements at the size asked for, 12 to 17 s |
| Flanged tee ×2 | as asked for, 14 to 16 s |
| Round-end cover ×2 | small details left out, 7 s |
| Round-end cover ×1 | small details left out, smallest angle 7.3° |
| Round-end cover ×0.6 | as asked for, 14 to 16 s |
| Thin round-end cover ×2 | refused, the face is named |
| Impeller ×0.6 | 6 to 20 s |
| Manifold ×2 | 5 to 8 s |

Faucet body, gearbox housing, manifold, tee fitting, heat sink and a cap with
a thread in its bore mesh at every size tried.

### Bladed wheels

The three wheels as the program proposes them, free and spinning, mesh and solution
together in the program on a busy machine with two threads.

| Size, mm | Radial compressor | Axial turbine | Guide vanes |
|---|---|---|---|
| 3.0 | 186 s | 308 s | 327 s |
| 2.5 | 173 s | 286 s | 393 s |
| 2.0 | 234 s | 283 s | 273 s |
| 1.8 | 243 s | 213 s | 248 s |
| 1.4 | 235 s | 507 s | 368 s |
| 1.0 | 376 s | 515 s | 329 s |

The mesh alone took 45 to 71 s in `tests/wheels.rs` at 1.4 to 3 mm (143 000 to 243 000 elements), two
thirds to three quarters of it for the improvement. The turbine at 3 mm keeps 2 227
elements with an angle below 10 degrees: its blades are thin against that size.

## Limits

The thin cover at twice the size (elements of 27 mm on a wall of 3 mm) fails on
a curved face, "a piece shrank": the rule of "Points beside curved edges" does
not cover a face curved both ways. The heat sink and the two covers need the way
without small details at some sizes.
