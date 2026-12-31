# Thin layers along faces

A stress that changes quickly below a surface (contact, a notch, a thin wall
in bending) needs thin elements there, but not along the surface. The user
gives the height of the first layer, how many times as high the next one is,
and the number. `kangal-volmesh`: `layers.rs`, `layers_fill.rs`.

## Method

The finished, improved mesh is changed; nothing before it knows of layers.

1. **Columns.** Every skin vertex of the layered faces gets a way into the
   material: one unit off each layered face at the vertex, none off its other
   faces. The shortest such vector is taken; at a corner between two layered
   faces it is the diagonal. Beside a face without layers it runs on that
   face, along an edge of the part on that edge.
2. **Running out.** Where the next face goes on smoothly (the end of a
   fillet) there is no room beside it: the column is empty and the layers
   end in a wedge. The same holds where the way would be more than 2.5 times
   the thickness.
3. **Stepping back.** The vertices move along their columns, in steps, as
   long as no element behind them gets an angle below 14°. The elements
   behind are smoothed in between. A column that cannot go the whole way
   keeps what it reached; all its layers are thinner in proportion and the
   mesh says so in its notes. Below a quarter of the way it goes back and the
   layers run out there. No prism may turn over: columns of a concave corner
   stop before they cross.
4. **Filling.** Below each skin triangle lies a prism per layer. It is cut
   into three tets by the order of its three columns, so neighbouring prisms
   cut the side between them the same way (Dompierre et al. 1999). An empty
   column drops the tets that would have no volume.
5. The sides of the layers on other faces become skin of those faces, pieces
   of edges are cut where the layers end. Middle nodes are put on the exact
   surface afterwards as for any other element; the nodes above a curved
   element follow its bend, so a thin one is not folded.

## Columns that go back

A column is looked at while it moves, with those beside it where they are
then. Where the layers run out some go back to the face later, and a prism
between a full column and an empty one can be left twisted. So before any
prism is made all are cut as they will be (`layers_fold.rs`); where a tet is
turned over, the columns around it go back by a third at a time, at last to
nothing. The layers are thinner there; they are not given up for the part.

## Limits

- Prisms are not kept as such: the solvers take tetrahedra. An element of a
  layer has the aspect ratio of size over height. Below about a tenth of the
  size Mesh Quality counts them as doubtful by angle, which is right for a
  tetrahedron but no fault of the mesh.
- A face named in two entries belongs to the later one.
- The layers of two faces close to each other share the wall between them
  only as far as the elements allow; they are never pushed through.

## Checks

`tests/layers.rs`: a flat end (heights to 1e-9, volume to 1e-12, three
elements per triangle and layer), a fillet with bolt holes, every face of a
grooved shaft, and layers far too thick for a wall.
