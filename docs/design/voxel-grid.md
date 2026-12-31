# Voxel grids, `kangal-voxel`

A stored voxel grid is the common ground of the Generative Texture workbench, of
topology optimisation and of fields that size cells.
The crate holds numbers only: no expressions, no physics, no documents.

## Types

| Type | Holds | Used for |
|---|---|---|
| `Frame` | origin, side of a voxel, number along x, y, z | every grid; values belong to the middle of a voxel |
| `Dense<T>` | a value for every voxel, x first, then y, z | densities, stresses, masks, sizes |
| `Sparse` | signed distances in bricks of 8³ near the surface; one mark for a brick that is wholly inside or outside | bodies: 400³ voxels take some MB instead of 256 |
| `Smooth` | reading between the middles, linear or by cubic splines, with the slope | leaves of expressions |
| `Range` | least and greatest value over a box, from a pyramid | intervals for the surface search |

`distance::signed_distance` makes distances from a level of any field. Each
voxel is given the nearest point of the surface by its neighbours and improves
it itself: with voxels of 0.5 mm a ring is off by 0.022 mm near its surface and
0.061 mm at its axis, 7.6 mm away. `parts` finds loose pieces, `blur::Cone`
averages, `threads` runs whole pieces of a list side by side with the same bits
for any number of threads.

## Rules that must hold

- **A value read between voxels lies between the stored ones around it.** Both
  reading rules have weights that are never negative. So the least and the
  greatest stored value bound a box without any assumption about the field,
  and the octree search of `kangal-implicit` prunes any field, not only distances.
- **The cubic rule does not go through the values.** It is true to linear
  fields (flat faces stay), and moves a curved surface inwards by about
  `h² / 3R` (h the voxel, R the radius).
- **The band.** A `Sparse` grid is cut at its band: an offset or a shell of it
  must not be larger. Under two voxels it is refused.
- `Sparse::of` needs a function that never overestimates the distance: it
  skips bricks by one value in their middle.

## In expressions

`kangal_implicit::GridLeaf` is a leaf: `distance` (a `Sparse`), `whole_distance`
and `field` (a `Dense`). A distance leaf ends with its grid; a field keeps the
value of the nearest place.

## Stored form

`Sparse::to_bytes`: `OXVG`, version 1, frame, band, runs of brick kinds, then
values as 16-bit whole numbers of 1/32767 of the band (little endian). Reading
checks every length and refuses damaged or newer data by name. A field
(`Dense<f32>`) has a form of its own, `OXVF`: frame, least and greatest value,
then a 16-bit whole number for every voxel between the two.

## In a part

`implicit::grids` in `kangal-model`.

- **Voxel Grid** (`Generator::VoxelGrid`, group MESH of Generative Texture)
  samples a body or another texture at every update: a bound of the distance
  goes into bricks directly (`Sparse::of`); a field that promises only its sign
  (a TPMS, a blend) is sampled whole and made a distance again from where it
  changes sign. The last sampled grid is remembered, so the dialog, its OK and
  the update make it once.
- **Kept grids.** `ImplicitBody::grids` holds grids as bytes, base64 in the file,
  at most 48 MB each. Any expression reads them as `grid0`, `grid1`, ..., beside
  the features `in0`, ... with their exact distance: so a body can be a grid with
  exact kept regions around it. *Keep in the part* of Voxel Grid stores the
  sampled one and lets go of the body.
- **Origin.** `GridOrigin` names the document, the study and the stamp a result
  depended on. The part shows it; whether it is out of date is told where the
  analysis is open, as the analysis reads the part and not the other way round.
- **Sizes.** The grading `Stored` lets the wall or strut radius of a fill follow
  the first kept grid when that is a field in mm, held between the feature's own
  value and `WallMost` / `RadiusMost` (`ImplicitBody::size_by_field`).
- **Past the band** a grid tells no distances apart. `Graph::reach` follows the
  band through offsets, walls and scales; an expression that goes past it is
  refused (`err_gt_band`) instead of meshed wrongly.

## From a mesh

A Voxel Grid also takes a mesh: an imported scan, a baked one, a conversion
(`implicit/grid_mesh.rs`, `kangal_voxel::scan`). Such a mesh may be open.

1. **Loose pieces.** Triangles that share corners hang together. A piece with
   less than `Pieces` percent of the area of the largest is left out.
2. **Holes.** The edges used once, less those used the other way round, always
   form closed rings (`scan/rims.rs`). Where several go on from a point the way
   back is taken, so the gaps beside a seam of unequal triangles are many small
   rings and not one across the part. Two rings that run along each other, a tear
   all the way round or an unseen ring, are joined into one, unless the gap
   would fold back over the surface as at the two sides of a thin disc. Each ring
   gets a cap: the corner whose neighbours are nearest to each other is cut off
   until nothing is left, so a flat opening gets a lid and a long tear is closed
   across. The size of a hole is the width of a round one of the area of its cap.
   One larger than `Holes` is refused with it, because an open mesh has no inside and a guess would hide it.
3. **Inside.** The winding number of the mesh with its caps is over one half. Far
   triangles count together as one patch (Barill et al. 2018), so a value costs
   the logarithm of their number. Two voxels nearer to each other than to the
   surface are on one side of it: only voxels at the surface ask for the number.
4. **Distance** to the nearest triangle, from the same kind of tree. A piece of
   a cap counts only where it parts inside from outside. The cap of an open
   underside runs over the bores in it, and the caps of the bores lie on it the
   other way round: both go, and the bore stays open.

Bricks are filled near the surface only, as for a body.

What it does not do: a hole is closed by the shortest way, not by going on with
the shape around it; walls thinner than two voxels are lost.

## Smoothing

`Smooth` (mm, the standard deviation of the mean) evens the distances out,
`kangal_voxel::smoothing`. A voxel's new distance is the mean of what its
neighbours say about it: `d(q) + (n(p) + n(q)) / 2 · (p - q)`, with `n` the
direction in which the distance grows. For a flat face that is exact. On a round
one the mean of the distances shrinks by `s² / R` and the mean of the tangent
planes grows by as much, so half of each keeps it. Neighbours whose direction
differs by more than about 50 degrees do not count: edges stay. What is left of
a change of volume is taken back by one step of the whole surface. More than one
voxel is done in passes, at most three voxels in all.

## Bounds over a small box

A leaf's interval over a box smaller than a voxel is cut down by the value in
its middle and the steepest step between stored neighbours. With the stored
values alone, every cell within two voxels of the surface seemed to hold some of
it: a mesh of 0.3 mm from voxels of 0.8 mm asked for ten times its cells and
was refused at the limit of 4 million.

## Not built

Several levels of bricks, and a grid as input of the display on the GPU.
