# Design note: sides of a part that are meshed alike

The two cuts of a sector of a wheel are copies of each other, turned about the
axis. With the same surface mesh on both, each node has a twin and the sides are
tied node to node: nothing is averaged between them
([loaded-states.md](loaded-states.md), "Wheels"). `MeshOptions::turned` asks for
it; code: `crates/kangal-volmesh/src/turned/`.

## How

1. **Edges.** Each edge of the first side is paired with the edge a turn brings it
   onto, whichever way that one runs. Both get the points of the one that has more,
   or whose number of divisions was given.
2. **Triangles.** The skin of the first side is laid onto the second, seen from the
   other side. The rest of the skin starts from the same edge points as always.
3. **From then on** every split and every flip on one side is made on the other at
   once, also when the tetrahedra or the sizes of only one of them asked for it. So
   the finer demand counts on both. What lies on the axis is its own twin.
4. **A tie of the tetrahedra** (four points on one circle) may stand one way on one
   side and the other way on the other. Then neither diagonal is flipped; the
   triangle is split instead. Else each side would undo the other for ever.
5. Vertices of the two sides are not moved for better elements. Those beside them are.

## When it cannot be done

The sides are meshed each for itself, a note of the mesh says why, and the solver
ties them by averages: the edges have no partners within 1e-5 of the element size,
thin layers along faces are asked for, a small detail was left out at one side only,
or meshing failed with the sides kept alike.

## Limits

* Parabolic elements: a middle node goes to the exact edge, or back to the chord to
  keep an element valid; when that happens on one side only, the two do not meet.
* The mesh of a Wheel Vibration or a Wheel Response study is not shared with other studies on the same settings.
* The same with a shift serves two bodies that share a face: [mesh-shared.md](mesh-shared.md).

## Tests

`crates/kangal-volmesh/tests/turned_sides.rs`: a sixth of a ring, finer on one cut, with
a hole beside one, and with cuts that meet on the axis: every node has its twin. Faces
that are no copies are meshed and named.
