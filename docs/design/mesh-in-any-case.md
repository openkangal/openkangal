# A mesh in any case

`kangal-volmesh/src/last/`. For a part that none of the other ways can mesh
([mesher-robustness.md](mesher-robustness.md), "Other ways") and only when it is asked for: **A mesh in any
case** under More in Mesh, or **Make a rough mesh in any case** where a mesh
failed. It gives sound elements, but follows the part only nearly. A mesh that can
be made exactly is never replaced by it. Layers that cannot be made do not lead here
either: without them the exact mesh is there.

## Steps

1. `skin.rs`: the triangles the part is shown with. Only two things are asked of
   them: is a point inside (winding number), and what is nearest. So small
   gaps, slivers and faces that cross do no harm.
2. `lattice.rs`: two grids of cubes, the corners of one the centres of the
   other, and twelve like tetrahedra per cube. Every edge from inside to outside
   gets its cut by halving. A lattice point nearer to a cut than 0.24999 of a
   long edge or 0.41189 of a short one is moved onto it.
3. `cut.rs`: the inside part of each tetrahedron, as one to three tetrahedra.
   Quadrilateral sides are split by a rule that reads only their own corners, so
   neighbours agree and the mesh closes. Angles between the sides stay within
   9.3 and 161.6 degrees.
4. `edges.rs`: steps 2 and 3 cut sharp edges (over 30 degrees) off. The corners of
   the mesh between two faces are moved onto their edge, first those for the corners
   of the part, when no element there gets an angle below 9 degrees. Three
   rounds, with the corners inside evened out between. What stays off is counted.
5. `output.rs`: the sets by face and edge names as in every mesh. A side belongs
   to the nearest face that looks the same way. Middle nodes lie in the middle.
6. `told.rs`: the distance from the mesh to the part and back, for the notes.

The whole mesh has one element size. It is the one asked for; when the volume is off by more than 3 %,
a piece is torn off or a loaded face is missing, 0.6 and then 0.36 of it.

## What is refused

- More pieces than the part has, or none, or a volume more than 10 % off: walls
  thinner than about one and a half elements tear.
- A load or support on a face without a side in the mesh, or on an edge of which
  less than 0.8 is there. Without this the load would vanish unseen. So the mesh, and
  its stamp, depend on where conditions stand, as they do with joined faces.

## Gaps

`close.rs`, with **Fill gaps narrower than** w. A ball of radius w/2 is rolled over the outside and the hollows
it fits in, on voxels of an eighth of w; what it does not reach counts as material.
Flat faces and those bent outwards stay exact, since the part itself is always inside.
Hollow corners come out rounded with w/2. A bore narrower than w is filled too.

## Told

The first note begins with NOT EXACT and carries the reason of the first failure. The
others tell the largest distances, how much of the skin is off by more than a tenth of an
element, edges cut off, faces missing, gaps filled, and settings that are not kept (local
sizes, layers, divisions, like sides). Mesh Quality says it in the verdict, a solution in
its remarks, Solution Quality as something to look at.

A distance d found on places g apart holds for the whole triangle as d + g/√3. It is measured
to the triangles the part is shown with, not to its exact surfaces.

## Known answers (`last/tests.rs`)

Ball of 10: size 4: 863 elements, 3998.74 mm³; size 2: 6894, 4146.43 (of 4188.79). A box of
20 × 14 × 10 with size 2 lacks 1.9 % with its edges cut off, below 0.5 % with them put
back. A slot of 3 under a ball of radius 2 is closed 0.677 deep, one of 5 is not.

## Not there

- Smaller elements in places.
- Several bodies with the room around them in one mesh (`space/`), and walls or
  plies meshed on their middle: they do not come this way.
- The widest way into a leaking skin: every body here is closed. It belongs to rooms
  inside a body with openings.
- Keeping the triangles of the part.

Source: F. Labelle, *Tetrahedral mesh generation with good dihedral angles using point
lattices*, UCB/EECS-2007-104, chapter 3; winding numbers as in
[voxel-grid.md](voxel-grid.md). Sharp edges, closing and the refusals are our own.
