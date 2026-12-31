# Cells that follow the flow

`kangal-flow/src/{marks.rs, read/follow.rs, grid/asked.rs}`,
`kangal-analysis/src/flow/{follow,closes}.rs`; rows in `flow_rows/cells.rs`.

## Which cells are halved

At the face between two cells each says what the value there is, by its middle and its slope. Where
the flow is smooth the two differ by about a quarter of the bend times the square of the size, at
a shock by the whole jump. The largest difference over all faces, over speed, pressure,
temperature and the carried share, each by its measure, is what a cell does wrong. Times its volume
it is what the cell counts for: without the volume the same number of cells is worse by a factor
of 1.4 on a thin layer (`follow_tests.rs`). For forces and losses cells count by their speed too,
and those at walls three times.

The worst cells that make up 70 % of the sum are halved, as many as may be; at a shock their
neighbours too, for it moves as it gets sharp. Faces towards a wall do not count: the law of the
wall bends the values there, which is no fault. Nor do k and omega, for omega grows without end at
a wall. A cell gets no smaller than a sixteenth of the first ones: a sharp edge would want that
for ever.

## Rounds

The cells are built anew each time from the walls themselves (`Fineness::marks`: a tree of places
with a size), so a wall is cut as finely as its cells are. The flow is carried over. It ends when
no number moved by more than asked for twice running, after the rounds that were allowed, or when
the cells are used up. How far off the numbers are is estimated from the counts of cells, since
the sizes are not alike.

The error is made in one place and may be seen in another, as in a thin layer from an edge far in
front: the result says so.

## Bends and gaps

A face that bends gets cells of at most `2 R sin(angle / 2)`, with the least radius its triangles
show. Across a gap `Fineness::across` cells are made by halving.

## Cells made elsewhere

`Mesh::brought` takes points, faces and which cells they part, and refuses what does not close, is
turned over, lies aside, or has an outer face without a name, each with its place. No file is read
yet, and such cells are not halved.

## Not built

* Refining over time, in moving rooms and with flames; making cells larger again.
* The weight of each cell for one wanted number in this study: its Adjoint has it
  ([adjoint-flow.md](adjoint-flow.md), "Cells for one number").
* Cells drawn long by the flow; tetrahedra and prisms: cells are cut cubes and flat layers.
