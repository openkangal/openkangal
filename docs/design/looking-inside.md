# Looking inside a result

A plane anywhere, what a value adds up to, a value of one's own, and what is left without the movement as a whole. All of it is in
Results; there is no command of its own. Code: `kangal-post` (`means`, `volume`, `swirl`, `rigid`, `overlay`),
`kangal-analysis/src/sums.rs`, `kangal-field` (`room_slopes`, `streak`), `kangal-model/src/params/own/` (the formula),
`kangal-cmd-analysis/src/picture/` (`own`, `sums`, `apart`, `still`, `room`), `commands/results/` (`own`, `inside`).

## The plane

`CutAt.normal` is a direction instead of an axis; `at` counts along it from the origin. A flat face gives both. The bodies are cut by
their elements as before. The room of a flow is read on points a grid step apart in the plane; square to an axis these are lines of
the grid itself.

## Sums

| Over | What | How |
|---|---|---|
| the section of the bodies | area, mean, range | seven points in each triangle, the value by the functions of its element |
| the section of a flow | area, mean, range, flow | triangles between points, straight between corners |
| the section of a flow | mean by what flows | `sum(u_n q) / sum(u_n)`, the product of two straight courses exactly |
| the bodies | volume, mean, part beyond the limit | tetrahedra, a parabolic one as eight; those the limit cuts are divided |

* The mean by flow is refused when less than a twentieth of what goes back and forth is left, and for a gas that is pressed together,
  whose density is not kept with the picture.
* A mean is refused when more than a hundredth of the area or the volume has no value. The part without one is told.
* The flow through a section is read from the points the picture keeps, so it is a little off what the solver balanced; the table of
  the openings has that. The sum of the solver's own flows from cell to cell would be exact on every plane: those are not kept.

## A value of one's own

`OwnValue` has the text, a name and a unit. The language is that of the parameters (`params/expr.rs`) with the fields as names, the
functions of `FieldFunc`, and `<` and `>` in `if`. These functions are no reserved words: a parameter may still be called `length`.

* **Kinds**: number, vector, tensor. A sum takes two of the same kind, a product a number with anything.
* **Units**: every branch has its powers of mm, kg, s, K, A and rad, held twice as large so that a root has them too. They are checked
  once, before any point. The power of something with a unit has to be a written number. A temperature in degrees Celsius takes no
  part in a product.
* **Running**: a list of steps for a stack, at most 2000, for 1024 points at once. Fields come in their own units and are turned to
  mm, kg, s, K on the way in (1 MPa is 1000).
* **No value**: a division by zero, a root of something negative, too large a number. The point stays without one through every later
  step, also through `min` and a power of 0; only the branch of an `if` that is not taken does no harm.

At the nodes of the bodies the fields are the averaged ones, and between nodes the result runs straight, as all other values of a
picture do. In a flow the formula is worked out at the points of the plane.

A formula that reads a name the result does not have leaves the picture without values and says which name. The text stays.

`Q`, `lambda2`, `turning` and `vorticity` come from the slopes of the velocity over one step of the grid to either side. In a gas
pressed together the even growth is taken out of the stretching first. In a plain shear flow the first three are 0. A surface round the
vortices would begin at `Q = (fastest speed / size)^2`; the picture has no such surface yet.

## Another mesh

The other study is read at a place from its 16 nearest nodes: the plane through them with the weight `(1-t)^4 (4t+1)`, `t` the
distance over that of the 17th. What changes evenly is read exactly. A place whose nearest node is farther than 0.7 of that reach is
outside and has no value. Bodies are not told apart: where two touch, their values mix.

## Without the movement as a whole

The best turn and shift of all nodes, each counted once: the turn is the eigenvector of the largest eigenvalue of a matrix of four by
four (Horn 1987). When two eigenvalues are alike no turn is the best one, and nothing is taken away. The stresses are not touched; those of
single elements are not shown then, because they are worked out from the displacements.

## Dye

A streak is where all grains are now that went through one place since the first moment kept. Steps of fourth order, no longer than half a
step of the grid; between two moments the velocity changes evenly. Moments farther apart than a tenth of a beat do not show the
true lines.

## Tests

`cargo test -p kangal-post`, `-p kangal-field streak slopes`, `-p kangal-model own`, `-p kangal-cmd-analysis picture`,
`-p kangal-commands --test analysis looking_inside`. The numbers they are held against: a ball in a cube, a vortex stretched along its axis
(Burgers), the parabola and the 1/7 power in a round bore, a turn of 30 degrees, an even slope, a swinging flow, a stress by hand.
