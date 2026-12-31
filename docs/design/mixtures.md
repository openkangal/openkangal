# Design note: fibres, cloth and grains as one even material

Built: the study Fibres in Resin with its Fibre Layers. Code: crate `kangal-mixture` (formulas, no window, no documents),
`forms/mixture.rs` in the model, `forms/mixture/` in the window. Material from Cell puts the result into the library, where a ply of a layup can
be made of it.

## Why a study of its own

Cell Constants looks at a cell on cubes, whose walls are the material of the part. Here nothing is cut into cubes, and the material of the part is
the resin. The tables of both have the same columns, so Material from Cell and the reports need no difference.

## Fibres all one way

Mori and Tanaka 1973 with Eshelby's tensor `S` of a spheroid. With `v` the share by volume:

    A = [I + S Cm^-1 (Cf - Cm)]^-1       C = Cm + v (Cf - Cm) A [(1 - v) I + v A]^-1

`S` is written in closed form for any length over diameter; near a ball the form loses digits and is mixed with that of the ball. Endless fibres
give the cylinder in a cylinder exactly. The resin is even, the fibre may have directions. The held growth `b = C a` of the mixture is
`bm + v Bᵀ (bf - bm)`, with `B` the strain in the fibre for a mean strain of 1: the relation of Levin without its division by the
difference of the stiffnesses. Conductivity follows the same scheme. A share by mass is turned into volume first.

6x6 matrices are written with a factor of the root of two on shear, so that products of matrices are products of tensors (`tensor.rs`).

## Fibres that lie many ways

The table of directions is the mean of `d d`. The mean of a stiffness that is even round the fibre needs the mean of four `d` too; it is
taken from the table by the hybrid closure (Advani and Tucker 1987). It is exact for one way and for every way, lets the fibres lie a little too
much one way between, and is not the same under every exchange of indices, so shear moduli carry its mistake. It is not mended by a mean
over the exchanges: that would lose the one-way case.

## A wall of layers

A moulded wall has fibres along the flow at its skins and across it in the middle. Fibre Layers holds a table: part of the thickness, parts along X
and Y. Each layer is the mean over its table; `kangal_composite::Laminate` gives what cooling does to a free flat piece. Alike on both sides of the middle
it only shrinks, unlike it bows. This is one of the causes of warping; the moulding study does not know the directions, since how
the flow turns fibres is not in it, so the table is typed.

## Cloth

Bundles are fibres one way with their own share. A thread that waves carries the same pull all along, so compliances are averaged over
400 places of a wave with the slope `atan(pi h/L cos)`. Warp, weft and the resin between them lie beside each other through the thickness: a mean
of stiffnesses. Through the layer heat passes them one after the other. In a stack the neighbours hold the threads straighter, so both lines
are given, waving and straight. When the threads are no longer square, X lies between them.

## Grains

Stiffness and compliance averaged over all directions (Voigt, Reuss) bound a metal of grains; the line in the middle is Hill's mean. The crystal
is the material of the part, which must have directions.

## The fibre found back

Five values of the ply give the five of the fibre by Gauss and Newton, with the step halved while the misses grow. With each value stands how much it
moves for one per cent in the test it hangs on most: the values across the fibre hang loosely on the tests.

## Known answers

Worked out by programs of their own, the tensor against the integral over all directions; resin 3000 MPa, 0.35; glass 72 000 MPa, 0.22; share 0.2.

| Case | Expected | Test |
|---|---|---|
| Endless glass | E1 16 811.16, n12 0.318613, G12 1617.165, G23 1529.266 | `a_long_fibre_is_a_cylinder_in_a_cylinder` |
| Glass 20 times as long as thick | E1 13 715.427, E2 4475.122; growth 19.2605 and 77.1014e-6 | `short_fibres_and_balls` |
| Every way | E 5823.886, G = E / (2 (1 + n)), within the bounds | `every_way_is_even` |
| Table 0.7, 0.2, 0.1 | E 7711.69, 4493.10, 4354.62 | `a_table_between_the_two` |
| Balls | lower bound of Hashin and Shtrikman, 4377.965 | `short_fibres_and_balls` |
| Carbon cloth, 60 %, h/L 0 and 0.05 | E 73 868.0 and 55 005.2 | `waves_make_cloth_soft` |
| Carbon ply | its fibre again | `the_fibre_of_a_carbon_ply_comes_back` |
| Crystal of 170, 120, 75 | K 136.67, G 41.67 to 55 | `a_cubic_crystal` |
| Two crossed layers of the short glass, 2 mm, cooled by 100 K | 4.97 mm on 100 mm, shrinks 0.442 % | `unlike_layers_bow` |

## Left out

Directions from the flow of a mould, fibres that touch or let go, strength, slip in grains, a table of directions for each place of a part.
The length of fibres after moulding and the waves of cloth in a stack were not confirmed against tests, so the study asks for them.

## Sources

Eshelby 1957; Tandon and Weng 1984; Mori and Tanaka 1973; Levin 1967; Hashin and Shtrikman 1963; Hashin 1983; Advani and Tucker 1987; Ishikawa and
Chou 1982; Hill 1952.
