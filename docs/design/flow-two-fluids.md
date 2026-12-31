# Two fluids in one room: free surfaces and cavitation

`kangal_flow::two` computes two fluids that fill a room together, on the cells of
[flow-core.md](flow-core.md). Two studies use it:

* **Free Surface**: a liquid and a gas that do not mix, over time. Level, force and pressure on
  the walls, pictures of the surface. `kangal_analysis::flow::compute_free`,
  form `FREE_SURFACE`.
* **Cavitation**: a liquid that boils where its pressure falls below that of its vapour,
  followed until it stands. `compute_cavity`, form `CAVITATION`.

The Splashing study ([grains-and-free-surfaces.md](grains-and-free-surfaces.md)) stays: parcels
take walls that move against each other, cells do not.

## A free surface

| Part | How | Where |
|---|---|---|
| Surface | in each cell a plane, turned until it cuts the shares of the neighbours best (Pilliod and Puckett 2004) | `front.rs`, `plane.rs` |
| Volume under a plane | closed form for a box (Scardovelli and Zaleski 2000) | `plane.rs` |
| Carrying | the volume swept through each face, cut by the plane; what would overfill a cell is held back (Zalesak 1979), so that every litre is kept and no share leaves 0 to 1 | `advect.rs` |
| Momentum | goes with the mass that was carried (Rudman 1998) | `momentum.rs` |
| Pressure | the pressure without the weight of the fluid, with a jump of `(density gas - density liquid) g h` at the height of the surface itself, not at the middle of the cell (Francois et al. 2006) | `pressure.rs` |
| Tension | `strength * curvature` in the same equation; curvature by columns of shares (Cummins, Francois and Kothe 2005), taken as what the slant gains from side to side of a column, so that a wall says its angle at its side (Afkhami and Bussmann 2008); where no column stands the mean of the neighbours, else how the normals turn | `bend.rs` |

As both sides of the pressure equation use the same differences, water at rest is a solution of
it to rounding, also in cells a wall cuts.

A cell with hardly anything of one fluid does not know where the surface lies: at a face the
heights of the two cells count by `share (1 - share)`. Where cells do not lie squarely, the
correction taken from the step before is at most half of the main difference, or it feeds
itself. The half of friction that couples the directions is taken at the start of a step and
held back where the fluid is so thick that this would not be stable.

A tank that moves is computed in its own frame: its acceleration joins the weight.

The step obeys the flow (a cell gives no more than 0.3 of itself), waves of the surface and,
with tension, `√(density h³ / 4 π strength)` (Brackbill et al. 1992): half the cells take eight
times the steps then.

### Gas that is shut in

`pockets.rs`. After every step the cells with more gas than liquid are walked; a room of them
that touches no opening with gas behind it is a pocket with one state: `p V^n` stays, `n` 1.4 or
1, `p` absolute. In the equation of the pressure each of its cells may grow by

    (1 - share) / (n p step) * (p of the pocket now - p)      1/s

so that together they give `-dV/dt` of the pocket at the end of the step (rows of one unknown
for the pocket would join all its cells). What the pocket holds is told as the volume it would
have at the pressure around; that adds up when pockets join and is shared by volume when one
parts, and gas that comes from the open air brings what its pressure says. A pocket of less than
a tenth of a cell is given up: such bubbles have no pressure of their own. A step is at most a
fifth of the time in which a ball of the pocket's size would turn by a radian.

With it a closed vessel can be filled; without it (`cushion: None`, files saved before) such a
case is refused.

### A level at an end

`levels.rs`. Behind such an end the liquid stands up to a height, still gas above it. At a piece
the pressure is that of the depth below the level; a piece the level cuts bears the mean over its
height, and a cell with a surface is held against that surface, so that still water stays still.
A wave let in adds `density g A cosh k(z + h) / cosh kh` below the still level,
`ω² = g k tanh kh`, and grows over its first swing.

An end that swallows waves says `p - density c u = known`, `u` out of the room, with `c = ω / k`
of the wave that comes in, else `√(g h)`: a wave that runs out with that speed is not thrown
back. One of another speed `c'` leaves a part `(c - c') / (c + c')`. A steady stream through it
shifts the level by `u √(h / g)`; the help says so.

### Pictures

The surface has other pieces at every moment, the skin of a study has not. So behind the
triangles of the walls there is a pool as large as the largest surface; the displacement puts
them in their place, and one that is not needed is a point without a value
(`forms/free_surface/seen.rs`).

## Cavitation

Liquid and vapour move as one, each cell with a share of both. Vapour grows in many small
bubbles of one size, by Rayleigh's law (Schnerr and Sauer 2001): with the share `a` of vapour
and the radius `R` of bubbles that make it,

    growth of volume = (density liquid - density vapour) / density mean
                       * a (1 - a) 3 / R * √(2/3 |p vapour - p| / density liquid)

It stands in the pressure equation as a straight line in the pressure, found again in four
rounds a step; without that the pressure would jump between boiling and falling together. A
vapour lighter than a thousandth of its liquid counts as one so light: its weight has no part
in the result.

Eddies follow their size (Prandtl 1925): 0.41 of the way to the wall, at most 0.07 of the bore.
At the wall the friction is that of the law of the wall of `turbulence/law.rs`.

The flow is followed for up to twelve fillings of the room. It stands when the mean of one
filling is that of the one before; the last mean is the result.

## Checked against

Tests in `crates/kangal-flow/src/two_tests`:

| What | Against |
|---|---|
| Still water in a round vessel, cells cut and halved | rest, and the weight on the wall |
| Collapsing column | front and height measured by Martin and Moyce 1952 |
| Sloshing in a tank | period of the linear wave, `ω² = g k tanh k h` |
| Tank that is pushed | the lean `a / g` |
| Drop | `2 strength / r` (Young and Laplace) |
| Surface between plates | `2 strength cos angle / width` |
| Sharp-edged slot that cavitates | `Cc √K` (Nurick 1976), with the jet of plane potential flow, `Cc = 0.622` |
| Growth of a bubble | Rayleigh |
| Column on shut in gas | period `2 π √(density L L0 / (n p))` |
| Closed tank that is filled | half the volume of gas, twice its pressure |
| Water between two levels | rest |
| Hump that runs out, wave that runs through | nothing thrown back; height and speed of the small wave |

## By formula

`kangal-handcalc/src/liquids.rs`, offered beside every study: a column on shut in gas, a broad
weir, the share of bubbles in a pipe (drift flux; its two numbers are typed, the ones shown are
examples), grains that settle alone and in a crowd, and a front that boils or melts.

## Sources

* Scardovelli, Zaleski: Analytical relations connecting linear interfaces and volume fractions,
  J. Comput. Phys. 164 (2000) 228.
* Pilliod, Puckett: Second-order accurate volume-of-fluid algorithms, J. Comput. Phys. 199
  (2004) 465.
* Zalesak: Fully multidimensional flux-corrected transport, J. Comput. Phys. 31 (1979) 335.
* Rudman: A volume-tracking method for flows with large density variations, Int. J. Numer.
  Meth. Fluids 28 (1998) 357.
* Francois et al.: A balanced-force algorithm, J. Comput. Phys. 213 (2006) 141.
* Cummins, Francois, Kothe: Estimating curvature from volume fractions, Comput. Struct. 83
  (2005) 425. Afkhami, Bussmann: Height functions for contact angles, Int. J. Numer. Meth.
  Fluids 57 (2008) 453.
* Brackbill, Kothe, Zemach: A continuum method for surface tension, J. Comput. Phys. 100
  (1992) 335.
* Martin, Moyce: Collapse of liquid columns on a rigid horizontal plane, Phil. Trans. R. Soc.
  A 244 (1952) 312.
* Schnerr, Sauer: Physical and numerical modeling of unsteady cavitation dynamics, ICMF 2001.
* Nurick: Orifice cavitation and its effect on spray mixing, J. Fluids Eng. 98 (1976) 681.

## Left out

* Bubbles smaller than a cell have no pressure of their own. Gas that is let into or drawn from a
  pocket counts at the pressure of the pocket.
* Boiling and freezing at a surface, and melt that moves: a surface has no heat of its own here.
  Only the flat front is offered, by formula.
* Bubbles or drops as a share with a slip, and two streams with their own speeds: the numbers for
  drag, lift and the push off a wall are not confirmed by an open source we read.
* Steep and breaking waves at an end; a beach. A level in a room that moves is refused.
* No eddies in a free surface; those of cavitation have no history, so the loss far behind the
  narrowest place is rough.
* The angle at the wall is the same whether the liquid comes or goes.
* Dissolved air, the noise and the wear of cavitation, bubbles that slip in the liquid.
* A part of a ring, and walls that move against each other.
