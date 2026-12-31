# Design note: a cell that repeats as one even material

Built: the study Cell Constants (patterns, honeycomb, a drawn cell, pieces by chance, waves), the command Material from Cell, and the stiffness in
Lattice from Result. Code: `kangal-generate/src/even_cell.rs`,
`kangal-handcalc/src/honeycomb.rs`, `forms/cell` in the model and in the window,
`commands/cell_material.rs`.

## What it answers

A part filled with a lattice has too many walls to mesh. Inside a large block of equal
cells the filling acts like an even material with directions, and its nine constants can
be found on one cell. The study needs no mesh: it takes the material of the analysed
body and, for the choice *Body of the part*, its shape.

## The cell on voxels

The cell is cut into cubes, each with the filled part of its volume as its stiffness.
Opposite faces of the cell belong together. The cell is strained in six ways one after
the other; what the cubes move beside that is solved for, and the energy gives the 6x6
stiffness (Guedes and Kikuchi 1990; Hassani and Hinton 1998). The solver was there
already for the laws of even stress (`kangal_topology::elastic::repeated`).

`Directions::of` turns the stiffness round and reads the moduli, ratios and shear moduli
along the axes of the cell. `coupled` says how much a pull along an axis also shears the
cell: such a cell lies askew, and nine constants leave something out. That is told.

Every cell is computed on the asked number of cubes and on two thirds of them. The
largest change of a modulus is shown with each line: thin walls need many cubes. A cell
that holds nothing in some direction is refused.

The size of a pattern's walls is found from the typed share by halving. A share that no
wall gives is an error for the wanted one, and only left out of a range.

*Body of the part*: the box around the body repeats, or a larger one that is typed. Its
sides must be multiples of a common length to within one per cent, else cubes of one size
do not fit. Gaps may hold a filler with constants of its own.

## Heat and growth

* **Conductivity** (`conducting.rs`): one temperature for each node, three solutions with a mean slope of 1 along each side; the mean flow is
  the conductivity. Cubes the wall passes take the mean by their share.
* **Growth** needs no solution. Of two stuffs the growth follows exactly from their stiffnesses, their growths and the stiffness of the whole
  (Levin 1967): `a = a1 + (S - S1) (S2 - S1)^-1 (a2 - a1)` with the compliances `S`. An empty cell grows as its walls do. A growth of 0 in the
  dialog says it is not known, and then nothing is told.

## Pieces by chance

Balls or rods with round ends of the part's material lie in the filler (`kangal_mixture::Strewn`). They are laid one by one into a box that repeats,
also over its borders; one that comes closer than 5 % of a diameter to another is laid anew, and after 100 000 refusals the share is
refused. Directions of rods are normal numbers stretched until their mean fits the asked parts within 0.02. The number of the throw brings a box back.
The result is the mean of three boxes and of a fourth one with twice as many pieces; the largest difference from it is shown as the doubt.

## Waves that do not pass

From cell to cell a wave changes by a phase only (Bloch), so opposite faces are tied with this factor and one cell tells all waves:
`K(k) u = w² M(k) u`, solved as a real system of twice the size, in which each wave comes twice. The phases go along the edges of
the block of all directions: none, X, XY, XYZ, none for a pattern, nine legs for a drawn cell. What lies between two curves
over the whole way does not pass. Ten cubes along the shortest side keep each place at a few seconds; waves then come out a few
per cent too fast. Places off the edges of the block are not looked at, as is usual. Damping is left out.

## Honeycomb

By formula, for walls up to 0.2 of the side of a hexagon (Gibson and Ashby, chapter 4).
Y runs along the ribbon, where two sheets are glued and the walls are two foils thick, Z
along the cells. The shear stiffness along the ribbon has two bounds; the lower one is
the result and the upper one is said.

## Into a material

Material from Cell writes the line of a filled share into the user's library, orthotropic
and marked as estimated, with the case it came from as its source. The expansion and the
heat capacity of an empty cell are those of its walls. Strength is not told by constants,
so there is none. The document does not change.

A static case that takes one stiffness for all directions uses that along X and says so;
using all nine is the work of orthotropic solids in the solver.

## Known answers

| Case | Expected | Test |
|---|---|---|
| Full cell | constants of the solid | `a_full_cell_has_the_constants_of_its_solid` |
| Two kinds of layers | closed form (Backus 1962; Jones) | `a_layered_cell_has_its_closed_form` |
| Thin cubic bars | E a little over a third of the share | `a_cubic_grid_of_struts` |
| Any pattern | bulk stiffness below the bound of Hashin and Shtrikman 1963 | the same, and the session test |
| Layers | conductivity beside and after each other; growth along and across by hand | `layers_pass_heat_beside_and_after_each_other`, `layers_grow_by_their_closed_form` |
| Balls by chance | between the bounds of Hashin and Shtrikman | `balls_by_chance_keep_the_bounds` |
| Rod of steel and plastic, 50 mm each | `cos kL = cos a cos b - (z1/z2 + z2/z1)/2 sin a sin b`; nothing along it from 3829.80 Hz | `waves_in_layers_have_their_closed_form` |
| Regular honeycomb | 1.155, 2.309 and 0.577 times powers of the slenderness | `a_regular_honeycomb_has_the_factors_of_the_book` |

## Left out

Strength and buckling of the walls, conductivity across a honeycomb, walls that are
orthotropic themselves, plates of one cell in height (their bending is not that of a
block), slip in the grains of a metal. Fibres, cloth and grains by formula are in
[mixtures](mixtures.md).
