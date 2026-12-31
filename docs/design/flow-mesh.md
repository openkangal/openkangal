# One mesh for strength, heat and flow

There is one mesh step in an analysis. Strength and heat make tetrahedra from it; a flow
makes its own cells ([flow](flow-core.md)) and takes from the step what holds in single
places, so that a refinement is told once.

| In the mesh step | Cells of a flow |
|---|---|
| a size on faces | cells at these faces are halved until they are no larger |
| a size in a region | the same for every cell the region reaches into |
| a size or a number of elements on edges, joined faces | nothing: cubes follow no edge |
| thin layers | flat cells along the walls, with the heights typed ([flow-layers](flow-layers.md)); where they differ from face to face, those with the lowest first one on all |
| the size of the whole mesh, its order | nothing: the study has a size of its own, for a passage needs other cells than the wall around it |

`Fineness::on_faces` and `Fineness::within` hold what is asked for (`grid/asked.rs`). A cell is
only ever halved, so a size larger than the cells changes nothing. In a corner another face
may be nearer to the middle of a cell than the one with the size; its eight corners are asked
as well.

Free Surface and Cavitation ([flow-two-fluids.md](flow-two-fluids.md)) take the same sizes
(`StudyKind::makes_cells`).

The Mesh input of a flow may stay open: then it has no such sizes, and nothing is missing.
The stamp of a flow holds these sizes only where there are some, so what was computed without
them stays up to date.
