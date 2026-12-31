# Design note: Adjoint of a flow

The engine behind [adjoint.md](adjoint.md) for Flow through a Part (loss of
pressure) and Flow around a Part (force on the walls):
`kangal_flow::Movable`, `crates/kangal-flow/src/adjoint/`. Steady, laminar or turbulent,
liquids and slow gases.

Loss of pressure, force on the walls, a volume per second, and how unevenly the
flow leaves: `sqrt(sum A (u - U)² / sum A) / U` over the open ends, with `u` the
speed through a piece and `U` its mean. The moment on the walls about a line. The swirl of
what leaves, `sum q (r x u).a / (R sum q u.a)`, with `r` from the middle of the opening, `a`
square to it and `R` the radius of a round one of its size. The mean speed of a flow that a
force drives past repeating sides (engine only).

Of a flow that carries heat: the mean temperature `T = sum q T / sum q` of what leaves, how
far it is off that mean, `sqrt(sum q (T_i - T)² / sum q)`, the heat the walls give, and the
hottest place of the walls whose temperature is not given. The largest value has no slope, so
that one is `T0 + (sum A (T - T0)^20 / sum A)^(1/20)`, with `T0` the lowest temperature that is
given: a little below the hottest piece.

## Method

The discrete adjoint: the balances of [flow-core.md](flow-core.md) as they
stand when nothing changes any more, second order, in the same cells. Unknown
are velocity and pressure in the cells and what passes each piece of an
opening where the pressure is known.

1. The flow is settled to 1e-6 (`Solver::steady`).
2. `back.rs` goes through the balances backwards: the transposed matrix times
   weights, without the matrix.
3. `rounds.rs` solves for the weights. One step is a round of the flow
   backwards (first the pressure, then the velocity, with the equations of
   first order that hold a round back); conjugate residuals carry it to the
   full equations. No round of the flow is stored; 12 to 40 steps are kept
   against each other.
4. `shape.rs`: how the weighted balances change with volumes, areas and the
   ways to the faces, velocity and pressure held. One face at a time on a tape
   (`tape.rs`), the gradients by hand (`scheme/gradient_back.rs`).
5. `grid/moving.rs`: from there to the walls.

## Turbulence

With eddies that are held while the walls move the answer is another one, not a rough
one: at a given push the flow of a channel then changes 1.8 times too strongly with its height,
and a result that weighs gain against room changes its sign. At a given flow the loss comes out
right by accident, so that case proves nothing. Here `k` and `omega` are unknowns like the
velocity.

* **One formula for both.** The factors of `usual.rs` and `tunable.rs` and the laws at walls are
  written for any number (`turbulence/real.rs`): the rounds of the flow put plain ones in, the
  adjoint ones that carry their slopes (`turbulence/followed.rs`). Of a cell the slopes of five
  values with seven inputs are kept: what is left of both balances, the added viscosity and
  its parts that spread `k` and `omega`, with `k`, `omega`, shear, turning, the slope of k along
  that of omega, the distance to the wall and the energy made at one.
* **Limits.** Of two numbers the larger has the slope of that one; which it is is held.
* **At walls** the friction velocity is known by `u* f(u* a / nu) = speed`: that is
  differentiated, not the rounds that solved it. Friction changes by
  `2 / (1 + y+ f'/f)` times the change of the speed: 1.7473 at y+ = 100. `omega` and the
  energy made are given there and follow it.
* **Given values** (`omega` at walls, a value at its least) have the balance "it is that value".
* **The part of a gradient that counts** (`solve/reach.rs`) is below 1 in many cells of a
  turbulent flow. It is followed there (`solve/leads.rs`), in a laminar one held as before.
* **Distance to the wall:** to the piece of a wall that is nearest, as `turbulence/away.rs` has
  it; the piece goes with its wall, the middle of a cell with its cut.
* **Settling.** The rounds judge mass and forces only, so `solve/still.rs` goes on until `k` and
  `omega` stand as well; a turbulence that does not is refused.
* **Weights** of `k` and `omega` are told for changes as parts of the value, since `omega` differs
  a millionfold. A step is that of the flow, with the added viscosity counted twice (its share
  where it follows the shear), then one for each of the two.

## Heat

The flow does not feel the heat it carries, so the temperature is gone through first and by
itself (`warm.rs`):

1. The flow settles, then the heat on it (`solve/still.rs`). The balances of `scheme/carry.rs`
   are written once more for any number, with their limits, and have to hold to 1e-3 of the
   heat at work.
2. The weights of these balances: transposed, conjugate residuals, one step the balances of
   first order. The temperature behind a film hangs on the gradients and these on it: gone
   round until nothing is left.
3. What the weights say of the mass flows, of the added viscosity (over 0.85 it spreads heat)
   and of the speed past the walls (by the law of the temperature in a layer) becomes a part of
   what the equations of the flow start from (`Seeds`).
4. The shape enters the balances of the heat by itself (`warm_shape.rs`) and is added.

Heat given per area stays so per area; a heater makes so much in each volume. Refused: a fluid
that rises where it is warm (there flow and heat are one system), heat through bodies, heat of
friction, properties that follow the temperature.

## Turning zones

A cell of a zone that turns sees the flow less what it sweeps, `(w x r).A`. Backwards this is
the same number, in the balances of forces, of the turbulence and of the heat; the force
`-rho w x u` turns into `+rho w x` of the weights. With the shape two things come in
(`turning.rs`): what a face sweeps hangs on its area and place, and a wall that turns is faster
farther out. A blade in its zone pushes the fluid away, `rho v.A`, one that is round about the
axis only drags it along. The zone stays where it is, and so does which cells belong to it.

Refused by name: the one quick equation, single stresses, corrections for bends, corners and
warm layers. Flat cells along walls are not taken: the study computes without them.

## How a wall enters

A cell knows a wall only by the distances at its corners; the cut is linear
between them. So the change goes from the shape of a cell to its eight
distances, by cutting it again with each distance a hundred thousandth of a
cell larger and smaller, and from there to the wall: where the wall moves by
`h` out of the material, a corner has `h` less, at the point of the wall that
is nearest to it. A corner in the middle of a side of a larger cell passes its
share on to the ends of that side. On a wall that lies on the lines of the
cells, the cut into the cell is taken, since the other side is another cell.

Taking only the friction (viscosity times both slopes at the wall, the usual
formula of the continuous adjoint) was tried first and left: the parabola the
friction is computed by makes the weights in the first cell a quarter too
small, and the result a third (plates, 16 cells across).

## Held, and always said

* Which cells there are, and which small part joins which cell. A movement of
  some tenths of a cell changes that; the result then jumps by the error of
  the cells, which no derivative shows.
* Inlets, openings, filters, fans, heaters and zones that turn stay where they are. At
  an inlet with a volume per second that volume is kept, at one with a speed
  the speed.
* Where a wall turns back from the rim of an opening, how the piece of a cell at that edge
  is shared between the two: within a cell of such an edge the values are rough.
* A speed at an inlet that differs from place to place: held on each piece, though
  a wall that moves shifts the middle of the pieces beside it.
* How much of a cell lies in a filter.
* The tie between the pressures of neighbours (Rhie and Chow): held, of second
  order.
* Walls without friction: left out, listed in `held`.
* A temperature or a heat by place on a wall: held on each piece.

Refused with the reason: gases that burn, discs of blades, gases that are pressed together, warm
fluid that rises, flows over time, a flow or an adjoint that does not settle.

## Cells for one number

When the study of the flow refines until its numbers stand (`Follows`,
[flow-following.md](flow-following.md)), its adjoint does the same for the one result it is of,
with the same limits (`kangal-analysis/src/flow/cared.rs`, `adjoint/halves.rs`, `adjoint/rest.rs`).
After D. A. Venditti, D. L. Darmofal, J. Comput. Phys. 164 (2000) 204, eq. 16, 20 and 22. With the
settled flow `U` and the weights `y` of its balances, both in the present cells:

1. The same cells are made with every one halved. No flow is computed in them.
2. `U` and `y` are carried there: on the straight line through the cell each one came from
   (`U1`, `y1`), and on the parabola (`U2`, `y2`). On a wall `y` is known: the way the result
   counts the force there, turned about, or 0. What passes the openings, and its weight, follow
   from their own balances.
3. There the balances leave over `r = R(U1)`, and the transposed ones `s = R'(U1)^T y1 + J'`.
4. The mended result is `J* = J(U1) + y1 . r`. A cell counts for the sum over its halves of
   `(|(y2 - y1) . r| + |(U2 - U1) . s|) / 2`.
5. It ends when `|J* - J|` and the sum of all cells are within the band asked for. Else the worst
   eighth of the cells is halved, the flow goes on from the one before, and so on.

What is shown is `J` as computed in the last cells, never `J*`: that one is told as a remark. The
halved cells may be four times as many as the study allows for its own.

What is known of it, all with small programs of their own:

| Case | Cells | `J` off by | `J*` off by |
|---|---|---|---|
| Carried and spread along a line, even cells | 80 | -1.6e-5 | -3.8e-6 |
| The same, 160 | 160 | -4.2e-6 | -1.0e-6 |
| The same, halved by what they count for | 47 | -1.4e-5 | -2.9e-6 |
| The same | 92 | -3.6e-6 | -8.2e-7 |
| Mean speed in a square duct, 0.035144 | 8 x 8 | 4.8e-4 | -2.1e-4 |
| The same | 16 x 16 | 8.7e-5 | -5.2e-5 |

So on the line six tenths of the cells do as well. In the duct `J*` is only about twice as near,
for straight lines bend at a wall in every cell; `|J* - J|` is 1.4 to 1.6 times the real error
there. It is an estimate on the careful side, not a better result.

Left out, since nothing known stands behind it:

* Turbulent flows: `omega` is given at walls and grows without end towards them, so the straight
  line of a cell says nothing there, and halving a cell at a wall below y+ 30 leaves the law of the
  wall. Refused by name.
* Results of the heat: refused by name.
* Two results at once: cells are for one of them, and two sets of cells have no pieces in common.

## Not covered

Sectors of a ring.

Cells for one number, written and not run yet: `adjoint_halves_tests.rs` (the duct of the table, a
ball whose drag cares for the cells about it), `adjoint_tests.rs` (what is left over against the
balances written down once more), `kangal-analysis/tests/flow_case.rs` (oil in a pipe).

## Tests of the turbulent part

Written, not run yet: `adjoint_eddies_tests.rs` (every unknown and every number of the cells
against small steps; a driven channel, where by the units alone the flow changes three times as
strongly with the gap as with the push; plates between two pressures with a rough wall; a bend
at a given flow), `turbulence/followed.rs` (slopes of a cell and of the law at a wall). Allowed for
the bend: 5 %, with 20 cells across.

Of heat and turning, not run yet either: `adjoint_warm_tests.rs` (temperatures, mass flows and
every number of the cells against small steps), `adjoint_tests.rs` and
`adjoint_eddies_tests.rs` with a ball that turns with a part of the room, and
`adjoint_moved_tests.rs`: heated plates between two pressures, where the fluid leaves `2 q L W /
(rho c Q)` warmer and that falls with the third power of the gap, and a ball that turns slowly,
with `8 pi mu w r³`.

## Against walls that have moved

The same case settled again with other walls, the difference over the step
(`adjoint_moved_tests.rs`).

| Case | Same cells | Really moved, other cells |
|---|---|---|
| Plates, volume per second with the gap | 0.001 % (steps of 0.01 cell) | |
| Ball in a stream (Reynolds number 26), drag with its radius | 0.4 % | 3 % to 8 % (cells at the ball 0.4 of its radius), 2 % and 4 % (half and a third of that) |
| The same, drag with its place along the stream | 1.2 % of the change with the radius, 0.7 % with half the cells | |
| Plates, unevenness at the end with the gap (flow not settled) | | 36 % and 2.6 % (10 and 20 cells across), 1.9 % (40) |
| Bend, loss with the width of its bore | its cells change at once | 4 % to 6 % (8 cells across), 2 % to 4 % (12), 0.5 % to 2 % (17) |

The unevenness answers little to the gap on the coarsest of these cells, and with the
other sign than on the finer ones: with fewer than about 20 cells across a passage neither
the number nor its change is to be relied on.

"Same cells": the same small parts join the same cells, so the result has a
slope. Between them it jumps, and a difference over a small step says nothing
about the wall: the drag of the ball over a step of 0.002 of its radius is 7 % off.

## Literature

O. Pironneau, "On optimum design in fluid mechanics", J. Fluid Mech. 64 (1974);
M. B. Giles, N. A. Pierce (as in adjoint.md); C. Othmer, "A continuous adjoint
formulation for the computation of topological and surface sensitivities of
ducted flows", Int. J. Numer. Meth. Fluids 58 (2008); A. Griewank, A. Walther,
"Evaluating Derivatives" (SIAM, 2008). No code of other programs.
