# Infill: the fills of a 3D printer

- **Code:** `crates/kangal-implicit/src/infill/` (patterns, outline, tree), `crates/kangal-model/src/implicit/infill.rs` (the
  feature's expression, leaves, the density that came out), `crates/kangal-model/src/artisan_infill.rs` (the block),
  `crates/kangal-cmd-texture/src/commands/gen_texture_infill.rs` (the dialog's rows).
- **Tests:** beside the code, and `crates/kangal-commands/tests/texture/session_infill_tests.rs`.
- **Beside it:** [implicit-core.md](implicit-core.md) (TPMS Fill, Lattice Fill), [surface-texture.md](surface-texture.md) (Voronoi
  Fill). They stay as they are; Infill repeats none of them.

## One leaf, one wall

Every pattern is a leaf that gives the distance to the **middle** of the nearest wall. The expression takes half a wall off it: a
constant, or a field (along the build direction, by the distance from faces or from the surface, a kept field of a stress). So
one pattern has one formula, whatever its wall does.

The patterns that repeat are true distances (their value never changes faster than the place), so the search for surface cells
may skip what is far:

| Pattern | Walls |
|---|---|
| Lines, Grid | one or two sets of planes |
| Triangles, Triangles with hexagons | three sets 60 degrees apart, through common points or the third moved by half a cell |
| Honeycomb | the borders between middles on a hexagonal net |
| Wavy | quarter circles, bent to one side and the other in turn |
| Cross | crosses of five squares that cover the plane |
| Cubes on their corner | three sets of planes at right angles, all at one angle to the build direction |
| Quarter cubes | four sets across the directions of a tetrahedron, one moved by half a cell |
| Honeycomb in space | the borders between the corners and the middles of cubes |

They stand in the middle of the body's box, with the build direction as their third axis.

## Density

The cell follows from density and wall by counting: 40 000 places spread evenly over many cells are sorted by their distance from
a wall in cells; the one at the share asked for gives half a wall in cells. That holds for every pattern, walls that cross
counted once. What came out is counted the same way in the finished shape (60 000 places in the body's box), for the whole body
and for what lies under the skins. It does not depend on the preview's mesh.

## Along the outline

Rings, the spiral, the tree and a side skin of its own thickness need the depth under the outline **at a height**, which is not the
distance from the surface: under a flat top that is small everywhere. The body is therefore read in layers (up to 200 along its
longest side, 3 million nodes). In a layer the places where the outline crosses the grid give each node beside it a nearest
point, and nodes hand these on to each other. Between two layers the depth is a mean, except where the outline jumps, as on a
step: there the layer that is inside counts.

The last four bodies read are remembered, so a change of cell, wall or pattern does not read the body again.

- **Rings** begin a cell under the outline: the outline itself is the skin's place.
- **Spiral**: rings that move in by one cell on a turn about the middle of the box, their distance corrected for the slope.

## Tree

A branch begins under every place of a square net where the top of the body slopes less than 50 degrees. Going down in steps, the two
nearest lean towards each other and go on as one; one that has a wall nearer than another branch leans on the wall. None leans
more than 45 degrees off the build direction, so each layer lies on the one below. A branch ends on the wall or the floor.

## Skins

With one thickness all round the skin is the wall of the exact distance. Otherwise the top is what a copy of the body moved down by
the skin does not cover, the bottom likewise upwards, both exact; the sides come from the depth under the outline.

## In the file

An infill is an implicit body of the kind `Graph`, whose document names the pattern in the member `infill`. The format of the part did
not change: a program that does not know the member still reads the expression, and tells the leaf `infill:...` as unknown. An
expression typed by hand loses the member and is a graph of its own.

## Open

- Depths come from a grid: a side skin over a curved wall may be wrong by a few hundredths of the grid's step, near a step of the
  outline by one step in height.
- A top narrower than the net of the tree may have no branch.
- Density that varies does so by the wall; cells do not change their size over the part.
