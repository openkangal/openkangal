# Bodies that share a mesh

Two things that save work and errors in structures of several bodies: equal bodies are meshed
once, and two bodies can get the same elements on the faces they share.

## Equal bodies

Twenty equal screws are one mesh. `rigid_copy` (`crates/kangal-analysis/src/copies.rs`) finds the
turn and shift that bring one body onto another; `Meshed::moved` takes the mesh along. It is used
wherever a study meshes its bodies (`crates/kangal-cmd-analysis/src/analysis_body_meshes.rs`), and
nobody has to ask for it.

1. **Alike.** Vertices, edges and faces are joined in the same way and numbered alike, as the
   instances of a part are. Two bodies drawn apart that only look the same are meshed each.
2. **The motion.** Three points of the first, far from each other: a vertex, the one farthest from
   it, and the one farthest from the line through both. Each gives a frame with its partner; the two
   frames give the turn. Main axes of the volume are not used: a round body has two alike.
3. **The proof.** All vertices, three points inside of each edge and points inside of each face have
   to meet within 1e-8 of the size, with the material on the same side. A mirrored body is no copy.

A body is meshed by itself when its settings differ, when a size holds in a region of space or in
another body, or when two of its sides are meshed alike. Settings beside a connection make sizes on
faces, so equal screws in unlike places may still differ.

The same mesh is not the same result: loads and neighbours differ.

## Same mesh on both sides

*Same elements on both sides*, a row of a connection between faces (`Connection::same_mesh`).

1. `same_faces` finds the faces of both sides that lie on each other with the same outline: every
   edge has its partner within 1e-5 of the element size, and the normals are opposite.
2. `mesh_pair` (`crates/kangal-volmesh/src/pair.rs`) sets the second body aside, takes both as one
   solid of two lumps and names the faces as two sides that a shift brings onto each other. From
   there on [sides that are meshed alike](mesh-turned-sides.md) does the work: every split and flip
   on one is made on the other, so the finer demand counts on both.
3. The mesh is taken apart again and each body gets its own, in its place.

A tie between equal meshes sets node equal to node, so bonded bodies move as one: a block of
40 x 10 x 10 in bricks, whole and as two halves, gives the same end movement
(`coupling/tie_tests.rs`). Contact between equal meshes has no error from unlike elements either.
Stress is still averaged by body, never over the shared face.

What holds for a whole body (sag, growth, elements round a circle) is the finer of both; the size is
that of each body, in a box round it.

When it cannot be done each body is meshed by itself and the notes of its mesh say why: no face with
the same outline, a body that is to be swept, has thin layers, rings, joined faces or elements asked
for across its walls, or a body that is meshed like another one already.

## Not done

- Faces that lie on each other only in part: cutting each by the outline of the other (an imprint).
  They stay tied over unlike elements.
- A body meshed like two others at once.
- The same mesh on two faces that a turn or a shift given by hand brings together; for the cuts of a
  sector there is [its own way](mesh-turned-sides.md).
- Round walls whose seams stand in different places are unlike outlines.

## Checked by

`crates/kangal-analysis/tests/copies.rs`, `crates/kangal-volmesh/tests/pair.rs`,
`crates/kangal-fe/src/coupling/tie_tests.rs`.
