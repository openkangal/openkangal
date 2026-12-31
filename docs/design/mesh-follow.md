# A mesh that follows a changed shape

A dimension changes a little, and a new mesh changes every element: the result moves by both, and
a small change of a result drowns in the difference between two meshes. Here the elements stay and
their nodes go along with the shape, so designs differ by their shape alone.

Code: `crates/kangal-field/src/follow/` moves nodes and knows no part; `crates/kangal-analysis/src/followed.rs`
knows which node lies on which face; `crates/kangal-cmd-analysis/src/design_bench/following.rs` uses it
for designs.

## When it may be tried

Both designs have the same vertices, edges and faces by their names, joined in the same way
(`same_shape.rs`). The first mesh is exact, and it is known where each node of it lies. Else a new mesh is made and the
reason is told.

## The outside

Each step holds the nodes of the one before.

1. **Vertices** go to the new vertices.
2. **Edges.** A node keeps its share of the length of its edge.
3. **Faces.** The nodes go smoothly with those on the edges of the face (below), then to the nearest place
   of the new face. On a whole ball or ring they keep their place on it.
4. **Middle nodes** go with the middle of their two ends and then onto the edge or face. One that was
   pulled off it for a better element stays off by as much.

What a node lay beside its edge or face before, it lies beside it after: a mesh brought onto the same shape is itself.

## The inside

**Radial functions.** The moves d_j of the outside corners X_j are carried by f(r) = (1-r)^4 (4r+1), r the
distance over the support, 2.5 times the longest side of the part, and a linear part:

    s(X) = sum w_j f(|X-X_j|/R) + b0 + b1 X + b2 Y + b3 Z,  sum w_j = 0, sum w_j X_j = 0

A linear change of place goes by the linear part alone and is exact; of points in a plane the direction across it has no term.
Up to 2000 corners each have a function. Of more, those with the largest rest are taken in until the rest is under
0.001 of the largest move or 0.05 of the shortest edge. The outside nodes always stand on their true places.

**Laplace's equation** where over 5000 functions would be needed: each corner goes by a mean of its neighbours.
Nothing in it keeps an element from turning over, and it is weak at inner corners.

Middle nodes inside keep their place beside the middle of their ends.

## Steps, and when to give up

The whole change is tried at once. When an element turns over, half of it, down to a sixteenth. A
new mesh is made, and the reason told, when that is not enough, when the worst element keeps less than
a given part (0.5) of the quality of the worst one of the first mesh, by shape or by Jacobian, or when more elements than
before are beyond the usual limits.

## Designs

`DesignBench::following` makes the mesh of the design as it is once and brings every other design there
from it, never from each other: a design has the same numbers whatever was computed before. The meshes are put beside
the analysis before the run, which finds them made; nothing in the engines knows of it.

- **Parameter Study**: *The mesh follows the shape*, on for a new study, off in files from before. The table says for each
  design what part of its quality the worst element keeps, or why the mesh is new.
- **Goal Search**: the setting *follow*, on for a block that is added now.
- A mesh whose own settings are varied is made anew: it is what is asked about.

A mesh that follows is not better than the first one. Where the shape makes a stress that the first mesh does not show, only
finer elements do: *Compute it on a finer mesh* follows from a finer first mesh.

## Numbers it is held against

Block 40 x 10 x 10 in 16 x 4 x 4 bricks, bent to an arc with its outside exact:

| Bend | Volume | Farthest inner node off, radial | by Laplace |
|---|---|---|---|
| 30° | | 0.0064 mm | 0.1016 mm |
| 90° | 3993.577572142 | 0.0177 mm | 0.3028 mm |
| 180° | 3974.347404577 | 0.0289 mm | 0.5927 mm |

A dent in its top turns the first brick over at a depth of 9.43 mm, by Laplace at 6.40 mm, and at 2.50 mm when
only the top moves.

## Not done

- The adjoint has its own way to move a mesh ([adjoint.md](adjoint.md)), by Laplace along the surface, on tetrahedra.
- A slope of all nodes with a dimension.
- Motion within a run: a fluid beside a moving wall.
- The rounds of a Goal Search do not show which design was meshed anew.
- Wheels, shells, slices and the cells of a flow are meshed as before; only meshes of volumes follow.

## Sources

- A. de Boer, "Computational fluid-structure interaction", thesis, Delft 2008, chapter 4: functions, side conditions, support.
- M. Staten and others, "A comparison of mesh morphing methods for 3D shape optimization", 20th International Meshing
  Roundtable 2011: Laplace's equation, and the order of vertices, edges, faces, inside.
- A. Shamanskiy, B. Simeon, arXiv 2006.14051 (2020): the weakness at inner corners.

The limits 1/16, 0.5, 2000 and 5000 are choices of ours.

## Checked by

`crates/kangal-field/src/follow/tests.rs`, `crates/kangal-analysis/tests/followed.rs`,
`crates/kangal-commands/tests/analysis/session_following_mesh_tests.rs`.
