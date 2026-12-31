# Geometry from results, `kangal-generate`

Everything here ends in an expression of `kangal-implicit`, so the Generative
Texture workbench, Convert to Mesh and Convert to Solid go on with it.

## Densities to a body (`body`)

1. Loose pieces without an anchored voxel (held, loaded, kept) go; how many is
   told.
2. The densities are continued three voxels past the sides of the space, so a
   flat side is cut by the exact space and not rounded by the average.
3. Average over a cone (2 voxels), level that keeps the volume, signed distance
   to it, stored as a sparse grid.
4. `((shape ∪ kept) ∩ (space ∪ kept)) − empty` with the exact shapes of the
   caller: bores and mating faces are exact, whatever the voxels. A blend may
   round the edge between the grown shape and what is kept.

`filled` tells how much of each voxel an expression fills (interval bounds
first, 4³ samples where the surface passes); `recheck` computes that body with
the loads of the optimisation and puts compliance, stress, volume and the number
of pieces beside those of the densities.

## A field to a size (`Sizing`)

A stress, energy or temperature in a grid (not a number outside the body)
becomes a wall, strut radius, texture depth or cell size: a range of the field
to a range of sizes, a power (0.5: a plate's thickness over its bending
stress), an average, and the most the size may change per mm (thick wins).
`Sizing::over` proposes the range from the 5th to the 95th hundredth of the
field. The result is a `GridLeaf::field` for any node that takes a thickness:
`tpms_graded`, `lattice`, `shell_field`, a texture's height by `mul_nodes`.

## Cells of changing size (`Warp`)

`p / size(p)` tears cells where the size changes. The three phases are instead
the functions whose slopes come nearest to the wanted ones (least squares, a
Poisson equation each). Sizes that change along one direction can be had along
it, across it only as a compromise: `WarpFit` tells the mean and largest error
of a cell's side and the skew. A leaf that reads any periodic expression at the
warped place; its interval comes from the stored phases.

## Cells as a material (`CellLaw`)

A cell with several wall sizes is homogenised (`kangal_topology::elastic::
repeated`) into a table of density, c11, c12 and c44. `shares` turns a sized
body into shares of three basis materials, and the voxel solver computes it as
one part: judged before a single strut is meshed.

**Walls of cells against published values.** The walls of a pattern once followed
the value of its function and were thicker where it is flat: a gyroid asked for
0.15 cells had the density 0.472, one with that thickness everywhere, along the
normal, 0.449. They are even now (implicit-core.md, "Walls of wave patterns").
The published values (Bioengineering 2023, 10, 515; 3000 MPa, 0.3, periodic) are
of even walls. An independent program, `c11` in MPa:

| | ours before, 24 voxels | even, 24 | even, 32 | even, 40 | published |
|---|---|---|---|---|---|
| Sheet gyroid | 916 | 841 | 834 | 826 | 809 |
| Schwarz P | 597 | 541 | 538 | | 523 |

The program and `CellLaw` agreed on the old walls (916 both; 597 and 596), so the
homogenisation is right and the 10 per cent were the walls. A test holds the even
walls to the second column. Voxels give 2 to 4 per cent too much at 24 to 40 along
the cell.

## Grown surfaces (`grow`)

The surface of a signed distance moves outwards where the stress near it is
above the aim and inwards below (Mattheck's growth), by at most half a voxel a
round, only in the voxels allowed and within a reach. `Aim::Even` keeps the
volume and returns the shape with the lowest peak; `Aim::Stress` takes the
material it needs. References: the elliptic hole of even stress in a plate
pulled 2 to 1 (axes 2 to 1), a shoulder fillet.

## The commands of an analysis

- **Optimise shape** ([optimise-shape.md](optimise-shape.md)): the study's body is
  the design space; the shape that is left goes into the part.
- **Lattice from Result** (below): the field sizes a lattice or a fill.
- **Even out stress** on faces of a body (fillets, holes):
  [even-out-stress.md](even-out-stress.md).
- **Improve shape** of chosen faces along the changes of a result:
  [improve-shape.md](improve-shape.md).

Not built: sizing a surface texture by a result, and telling the expected
stiffness of a sized lattice before OK.

## Lattice from Result

The command stands beside the results, not in the dialog of a fill: a part does
not know the analyses made of it, and an analysis can give its part a feature
(`given_feature`), as Shape into Part does.

- The value is read on about 150 000 voxels around the body, inside the element
  each middle lies in (`Sampled`). That needs the mesh of this session; without
  it the dialog says to compute again.
- `Sizing::over` takes the 5th and the 95th hundredth as low and high; the user
  can set both. The sizes in every voxel are kept in the feature
  (`ImplicitBody::size_by_field`), held between the least and the largest size.
- The filled share is measured on one cell of the pattern at six sizes and added
  up over the voxels in the body; it leaves out the skin.
- Refused: walls over 0.9 of the cell, bars with a radius over 0.45 of it.
- Changing the design does not change the sizes; the feature says which solution
  they came from.

Tests: `commands/results/sizes_read.rs`, and in the window
`crates/kangal-commands/tests/analysis/session_lattice_result_tests.rs` (thick walls
at the clamp of a bent arm).
