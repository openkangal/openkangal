# From hub to tip

What a row of blades does to a flow at every height, in a moment, before anything is computed in
cells. Code: `kangal-turbo/src/throughflow` and `kangal-turbo/src/sizing/axial_compressor.rs`.
The wheel itself: [bladed-wheel.md](bladed-wheel.md).

## The equations

Means round the turn, steady, without friction between the lines of the flow. Stations stand
between the rows; at each the balance of forces along the line from hub to casing gives how the
speed `Vm` along the lines changes with the height `l`:

    Vm dVm/dl = dh0/dl - T ds/dl - d(r Vt)²/dl / (2 r²) + Vm² kb (n·e) + Vm dVm/dm (m·e)

`m` is the way of a line, `kb` its bend, `n` the direction to its left, `e` that of the station.
Whirl `r Vt`, energy `h0` and losses `s` are carried along the lines. A row changes them: the
work is its speed times the change of the whirl; the whirl behind it is typed, or follows from
the angle the fluid leaves with; the loss is a part of the total less the static pressure in
front as the row sees them.

One round (`solve.rs`): the bends from parabolas through three stations; then station after
station the speeds, the one at the hub changed by halving until the whole flow passes; then new
lines at equal shares of the flow. Behind an angle the whirl goes with the speed,
`r Vt = r (w r + Vm tan b)`, so the balance is a quadratic in `Vm` from each line to the next; put
in one after the other the two swing ever wider where `tan b` is near 2, as at the tip of a fan. Only a part `1 / (1 + (H/d)²/8)` of the way to the new lines is
taken, `H` the height and `d` the way to the next station: a bend follows the place of a line with
the square of `H/d`, and whole steps never end from `H/d` = 4 on.

## What it refuses

- A flow that asks the fluid to run back: it separates there, and a mean has nothing to say.
- More than the ring can pass: the largest flow is told.
- Lines, or speeds, that do not come to rest.

Stations closer than an eighth of the height cost rounds and give no better bend. Within a row
nothing is computed. The layers at the walls are a typed part of the ring.

## Known answers

`throughflow/tests.rs`: a whirl as one over the radius leaves the flow even; one that grows with
the radius has the speeds 191.08, 159.38 and 99.23 m/s; between the walls `r² z` = 0.25 and 1 the
exact flow is `Vz = 2 z`, `Vr = -r`; the work of a row, its loss, and a gas pressed together
without losses by hand; the flow that chokes a ring.

## Where it is used

- Bladed Wheel, a fan: More > Checks of the flow > Flow from hub to tip. The fluid leaves by the
  blade angles and Carter's rule, without losses.
- The block Hub to Tip of a graph: one row, also vanes that stand, in a liquid or in air.

## Stages of an axial compressor

`sizing/axial_compressor.rs`, the block Axial Compressor Size. A mean line with the axial speed
held (Dixon and Hall, chapter 5): the number of stages follows from the pressure ratio, the
efficiency of a small step and the work a stage may do; every stage then does the same work. The
angles at the middle follow from flow, work and reaction; the solidity from the diffusion factor
the blades may have (Lieblein); the ring from the flow, with the radius of the hub, the middle or
the tip the same in all stages. The stator gets the next number of blades that shares no factor
with that of its rotor, or several would meet at once (at a reaction of a half all); its chord
follows, the solidity stays. Losses of the rows are typed: 0.03 is an estimate at a diffusion
factor of 0.45. Where the gas meets the rotor faster than sound the loss of a shock is added
(`shock.rs`: Miller, Lewis and Hartmann 1961), a square one at a mean Mach number; not to be
trusted above 1.5. The turning of the back of the blade up to the shock is typed.

By hand: flow 0.5, work 0.35 and reaction 0.5 give 53.47 and 33.02 degrees, solidity 1.3027 and a
stage efficiency of 0.9395; a ratio of 6 needs seven stages and warms the air to 512.18 K.

Left out: a loss from the thickness of the wakes (its formula is not confirmed), charts of the
angle a blade likes best, and how a stage runs away from its duty.
