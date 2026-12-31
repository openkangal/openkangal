# Large documents: where the time goes

- **Code:** `crates/kangal-kernel/src/{parallel,interrupt,triangle}.rs`,
  `bspline/closest.rs`, `measure/distance.rs` and `measure/distance/solids.rs`,
  `solid_distance/order.rs`, `boolean/chart.rs`, `hlr/model.rs`;
  `crates/kangal-implicit/src/texture.rs`; `crates/kangal-mesh/src/{keys,body}.rs`;
  `crates/kangal-model/src/clash/`, `workspace_load.rs`.
- **Tests:** in those files; timings in `kangal-commands/tests/timings`,
  `large_documents.rs` and `textures.rs` (feature `timings`: they need an
  optimized build and, the first, a folder with a product, `KANGAL_SPEED_DIR`).

The rule for all of it: a faster way gives the same result as the slow one,
and no result depends on the number of threads.

## Threads

`kangal_kernel::parallel::map` runs independent items on the threads of the
machine and gives their results in order, those of the plain loop. The
threads are counted for the whole program: a map inside a map takes up only
those the outer one leaves idle, so nested work neither multiplies the
threads nor waits on one long item. On the web it is the plain loop.

## Stopping inside an operation

`kangal_kernel::interrupt` holds a check the caller installs on its thread (a
cancel flag, a deadline: the kernel knows neither). The long loops ask it:
the subdivision and marching of intersections, the face pairs and pieces of a
boolean, the distance between solids. They return early, the operation says
`Stopped`, and nothing half done is kept in a cache. `parallel` hands the
check to its threads. A caller many layers above the kernel (the update, a
dialog) uses `interrupt::run` instead: a stop then unwinds the stack to it,
so that nothing in between takes a result cut short for an answer
(long-operations.md, "Stopping inside a feature").

## Splines

A signed distance to an extruded spline face asks for the closest point of
its curve, and an intersection asks for that hundreds of thousands of times.
Cutting the curve into Bezier pieces on every query, and sampling it again for
every smallest radius of curvature (the scale of the sampling steps), would not
end on a shape like the bore of a rotary engine's housing. A curve therefore keeps,
once worked out, its pieces cut until each has a single stationary parameter
(with boxes, and a box over every sixteen), its samples and its smallest
radius (`Bspline::derived`). It is derived data: not compared, not stored,
shared by clones.

## Distance before the boolean

`measure::solids_within(a, b, reach)`: the triangles of the tessellations, each
with how far its face may lie from it, bound the distance of every pair of
faces from below. The pairs within reach are measured exactly, the nearest
bound first, until the next bound is beyond the best distance.

The reach asked for may be far more than the distance, and then nearly every
triangle would be compared with every other. So a pair of near triangles is
looked for first, going to and fro between the bodies; how far it is apart, with
both sags, is more than the distance, and nothing beyond it is compared.

The triangles also say where: the exact search of a pair starts from the points
of its nearest triangles (and a few spread over the rest), and looks for a
crossing of the two surfaces only where the boxes of their triangles meet.

Where two parts lie along each other the bound of many pairs is 0, and it does
not say which touch. Among these the pairs whose triangles are nearest come
first: a distance of 0 ends the search, so a ring of vanes in its casing is
done with the two rounds that touch, not after all of its vanes.

A solid asked for against many others keeps what the search needs of it, the
triangles in a tree and its faces made ready (`measure::Net`,
`measure::nets_within`).

## Inside a face

`FaceChart::contains` need not compare a point with every boundary edge and every
side of the loops' polygons. A point farther from every edge than the band where
the polygons may err (told by the edges' boxes) needs the parity only, and the
parity asks only the sides at the point's height (`Slabs`): a face with a
hundred holes costs about as much as one with none.

## Distance to a solid

The fields of Generative Texture ask for the nearest of all faces and edges
at every corner of every cell. A tree over their boxes gives them nearest
first (`solid_distance/order.rs`), in the order the full sort gave, and a
texture's fade looks for the other faces only as far as it reaches.

The leaves of one expression ask at the same point: each thread keeps the
last nearest point of a solid (`SolidDistance::nearest`).

## The weight and the gradient of a texture

The weight of a surface texture compares the distance to the chosen faces with
that to the others. The nearest point of the whole solid gives the smaller of
the two: on another face the weight is 0, on a chosen one only the others
within the fade are asked for. The gradient is a central difference of six
values. Where the weight is 0 or 1 at the point with a margin of a few steps, it
is so at all six (a distance changes by no more than the way), and only the
pattern is evaluated again: the same bits for one or two distance queries
instead of fourteen.

## Meshing

The mesher numbers corners, crossings and cells by packed grid indices, looked
up in tables and in a map with a one-multiplication hash
(`kangal-mesh/src/keys.rs`). The edges of a mesh and the fans of its vertices are
put by vertex first and sorted only within one vertex (`MeshBody::by_vertex`).
A mesh that is a 2-manifold is left alone by the repair.

## Pieces of a boolean

The interior point of every piece of a face (a chart of its own each) and the
check of a spread class by a ray are worked out side by side.

## Opening a product

The front end finds the documents of a product one at a time. When it finds
one, the others in the queue are looked up in the same go and all are updated
side by side, then added in the order they would have been opened in
(`workspace_load.rs`). The files of Existing Component are opened the same way.

What each instance shows, its part moved to its place, is made side by side as
well (`workspace_placed.rs`), and only for the instances that are new or came to
another place: a component that is found, hidden or added leaves the others as
they are. A free-form surface that faces and the intersection curves on it share
is moved once and stays shared (`Solid::transformed`).

## Drawing views

The crossing of a sight ray with a free-form face is looked for from the
triangle it hits outwards and closed in on by false position, instead of a
scan of the whole tolerance and fifty halvings: the same crossing.
