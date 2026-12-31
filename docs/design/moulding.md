# Design note: filling a mould with plastic

A molten plastic is pressed into the narrow room of a mould. This note covers how thick the walls are, how the melt flows
between them, how the front goes on, and what is read from it. Built: filling, packing, cooling, warping and the search for a gate (`crates/kangal-mould`; Mould Filling and Gate Search studies).

| Piece | Where |
|---|---|
| Walls from the body, bodies that touch | `kangal_mould::thickness`, `cavity` |
| Across the wall: layers, flow, cooling | `gap` |
| Pressure | `pressure`, `walls` |
| Front, course of the machine | `fill` |
| Lines and air | `front` |
| Packing, cooling, sink marks | `pack` |
| Warping | `warp`, `forms/moulding/packed.rs` |
| Best gate | `gates`, `forms/moulding/gate_search.rs` |
| Study | `kangal-model/src/analysis/forms/moulding.rs`, `kangal-cmd-analysis/src/forms/moulding/` |

No fitted number of our own is in it. What was compared with a measurement is under *Checks*.

## The approach

Between two near walls the melt has no speed across, and its pressure is the same from wall to wall (Hele-Shaw; Hieber and
Shen, J. Non-Newtonian Fluid Mech. 7 (1980) 1). The mean speed is then `U = -K grad p`, with a `K` that follows from the wall and
the melt. This is written in space on the tetrahedra of the study's own mesh, `div (K grad p) = 0`, and not on a middle surface:

* nobody has to draw one, and ribs, steps and corners need no rule for how surfaces join;
* one element across a wall is exact, because the pressure does not change across it;
* where a wall is no wall but a lump, `K` is only an estimate. The study says how much of the volume that is (thicker than a fifth
  of the way along it).

Units: mm, N, MPa, s, K, mW. Parabolic meshes count by their corners.

## The walls

The thickness at a place is the diameter of the largest ball inside the body that holds it. For the middle of each tetrahedron
the nearest point of the skin is found; a ball that touches there shrinks until nothing of the skin is inside (the shrinking ball of Ma, Bae
and Choi, The Visual Computer 28 (2012) 7). Then every ball, the largest first, is given to the places in it. A ball holds a fifth more than its
radius, or the corners at the rim of a plate would seem thin. Where a rib of `t` meets a wall of `h` the ball is that through both
inner corners, `r = (h² + t²/4) / 2h`: the thick place that sinks later. A ball held in a rim goes on away from it until it touches
both sides of the wall, so corners are not told as thin where the elements are as large as the wall.

The direction across is that from the skin to the ball. At the rim of a plate the place of the skin can lie on the rim itself; then it is the
direction to the next place the ball touches, if the skin lies across from that one.

## The melt

The viscosity over shear rate after Cross, that at rest over temperature after Williams, Landel and Ferry:

    v = r / (1 + (r g / limit)^(1 - n))
    r = D1 exp(-A1 (T - T0) / (A2 + T - D2)),   T0 = D2 + D3 p

Between walls the stress is known and the rate wanted, `g = (limit / r) x` with `x / (1 + x^(1-n)) = s / limit`: one table of `x` serves all
temperatures. A power law `s = k g^n` is there for the checks.

Below a temperature the melt does not flow: the transition of an amorphous plastic, the start of crystals in the others. The flow goes out over
3 K around it so that a layer does not stop from one step to the next.

The volume over pressure and temperature is the equation of Tait in two domains; it is kept with the material (*Volume over pressure and
temperature*) and used from the packing on.

Of a plastic without crystals the lines of the melt and of the solid are followed to where they meet: at the printed transition they differ by up to 1 %
under pressure, and a wall would grow by that jump as it freezes.

The values and their sources are in material-data.md, *Sources*: only constants whose authors measured them and published them openly.
No table of a licensed library is in the program, and values that a paper took from one were left out (a PE-HD, an ABS, two PP).
Of the plastics of the library PS, ABS, PP and PC have a viscosity. Others are typed in the material window.

## Across the wall

Both sides are cooled alike, so half the wall counts: 12 layers, thinner towards the mould by 0.85 each, at every node. In each:

* conduction, to the mould through a contact (W/(m²·K)) or straight to its temperature;
* new melt from the nodes upstream, by the speed of the layer; the front brings its mean temperature by flow, as the core turns out to the walls there;
* the heat of shearing, stress times rate.

All three are taken at the end of a step, node after node from high to low pressure, so no step is too long. From the layers and the pressure slope `G` follow
the mean speed `U(G)`, by two places of Gauss in each layer, and `K = U / G`.

## The pressure

`K` depends on `U`. In each round the slope that gives the present speed is found for every tetrahedron, then the pressures. With an exponent `n`
rounds of a fixed flow come closer by `1 - n` from one side; the change is taken 1.3 times. It ends when the gates change by less than 0.2 %.
A place slower than a thousandth of the mean lets through as much as at that speed.

The equations are solved by conjugate gradients with an incomplete factor, from the pressures before.

## The front

A quarter of each tetrahedron belongs to each of its corners. A node is empty, partly or wholly full; pressure is solved in the full ones and is 0 before
them. What flows into the nodes of the front fills them. A step lasts until 30 % of the front is full, at most an 80th of the filling; what is too much for a node goes on to
those behind it, so the volume that came in is always the volume that is full. A place is reached when half of its share is full.

The machine drives a steady flow. When that asks for more than its highest pressure, it holds that one and the flow falls. From the switch-over on
(98 % full) it holds the pressure it had. It ends when all is full or when less than 1 % of the flow is left: a short shot.

## Lines and air

Fronts meet where, on the two sides of a plane through a node, the ways of the front run towards each other at more than 45° (180°: head on). The ways
are means over all tetrahedra within one and a half thicknesses, those farther from the plane counting more: from one tetrahedron to the next they waver by
up to 80° where nothing meets. Those right at the node have to show half the angle too, so that a line is not drawn beside itself. The front ends where a place is
reached later than all beside it. If no edge of the wall is there, the air has no gap to leave by: it is caught. Air that is pressed together is not
computed; it would hold the front back.

The clamping force is the pressure on the skin that looks along the opening of the mould; behind other walls it counts again.

## Runners

Bodies that touch are one room: the nodes of each that lie on the skin of another are joined to the corners of the triangle there, with a link that
lets through 30 times what the wall beside it does. So runners are drawn as bodies, and one shot can fill several parts. One plastic goes through all.

A round channel is no gap between two walls. It is counted as a gap of 0.6 of its diameter: for a thick liquid the same flow asks for
`h = D (12/32)^(1/2) = 0.61 D`, for a power law `(h/D)^(1 + 1/n) = (2n + 1)/(3n + 1) 2^(-1/n)`, which is 0.56 at `n` = 0.3, and for the same cooling
`h = D π / 4.81 = 0.65 D` (first terms of both series). One number for the three makes the pressure of a runner right to about 10 %.
Hot runners, which the mould does not cool, are not computed.

## Packing and cooling

After the filling the gates hold a pressure for a time. In each step the layers cool, the melt shrinks, and what flows in makes up for it:

    room (density(T, p) - density before) / step = density div (K grad p)

with the mean density over the layers, so a wall whose middle is still open passes pressure on although its skin is frozen. Mass is kept to the last digits.
A place whose pressure would fall below 0 has come off the mould: it keeps its mass at no pressure until enough flows in. The gates close when their middle is frozen; when
the pressure goes earlier, melt comes back out.

The computation ends when the middle of every wall is colder than the temperature at which the part is firm. For one wall that is
`t = h² / (π² a) ln(4/π (Tm - Tw) / (Te - Tw))`.

The shrinkage of a place is `1 - mass / (room x density at room temperature)`. The **sink mark** is an estimate: what a place shrinks across its wall more
than the median of the wall within four thicknesses, all of it on one side.

## Warping

Each place shrinks by a third of its shrinkage in every direction; the free part is solved with that strain on its own mesh. The best fit of a motion and an even
shrinkage is taken away: the mould is made larger by the even part, the rest is the warping. Only differences of shrinkage from place to place warp it
here. A mould that is warmer on one side, fibres, and crystals along the flow warp many real parts more.

## The best gate

For about 80 places, each the farthest from those before, the hardest way to any place is found along the edges of the mesh, a length counted over
`h^(1+n)` as the pressure of a power law does. For the places between them it is estimated from the same ways. The best that are not beside each other are filled;
the least pressure wins. One gate, no judgement of marks or lines.

## Checks

| Case | Compared with | Test |
|---|---|---|
| Speed between two walls, `n` = 1, 0.5, 0.25 | power law, within 0.2 % | `gap.rs` |
| Slab that is cooled at once | series of Fourier, within 1.2 % of the step | `gap.rs` |
| Frozen skin | `2 z sqrt(a t)`, within 2 % | `gap.rs` |
| Strip, `n` = 1, 0.5, 0.3 | `2 K / h (2 (2n+1)/n U/h)^n x`, within 3 % | `tests/filling.rs` |
| Disc, `n` = 0.4 | `2 K / h ((2n+1) Q / (n π h²))^n (R^(1-n) - r^(1-n)) / (1-n)`, within 4 % | `tests/filling.rs` |
| Strip of two thicknesses | the sum of both, within 5 % | `tests/filling.rs` |
| Volume that came in | volume that is full, to 1e-6 | `tests/filling.rs` |
| Runner beside a strip, on meshes that do not fit | the sum of both, within 6 % | `tests/filling.rs` |
| Round runner, `n` = 1 and 0.3 | `4 K / D (2 (3n+1)/n U/D)^n x`, within 12 % | `tests/filling.rs` |
| Cooling time of a plate | the closed form above, within 20 % | `tests/packing.rs` |
| Mass of the part | room, density and shrinkage; more pressure, less shrinkage | `tests/packing.rs` |
| Strip | the best gate is its middle | `tests/packing.rs` |
| Turned and evenly smaller part | no warping | `warp.rs` |
| Two gates; behind a hole | the line in the middle | `tests/filling.rs` |
| Plate, step, rib | drawn thickness, the ball at the foot of a rib | `thickness.rs` |

No published filling test was found whose shape, plastic and pressures are all openly printed: papers show the fronts as pictures, or name a grade without its
constants. So nothing here is compared with a machine yet.

## Left out

* The nozzle and hot runners.
* Weight, inertia and the elastic part of the melt; jets into thick rooms.
* The direction fibres take, and that they make the melt thicker along.
* A mould that is not everywhere as warm, and one whose sides differ.
* Pressed air.
