# Design note: flow and structure acting on each other

A flow bends the parts it passes, and bent parts let it pass in another way. Three questions, one
base: a flow whose walls move through the cells.

| Study | Answers |
|---|---|
| Flow and Structure | how far the parts bend when flow and parts stand still with each other, and what that does to loss, flow and force |
| Flow and Structure, followed over time | whether parts let go in the flow come to rest, swing or flutter |
| Flow through / around a Part with a Moved Part | what a flow does while stiff parts move in it as told: a valve, a piston, a flap |

## Walls that move (`kangal-flow`, `moving/`)

`MovingFlow` follows a flow of one even fluid step by step. The caller makes the cells for where the
walls stand in each step and gives their velocity; a step can be tried several times before it is
taken.

- **Cells.** They are cut from fixed lines (`Framed` keeps the bounds of the drawn walls), so cells
  away from the walls are the same in every step and keep their values to the last bit.
- **Earlier values** (`kept.rs`). The same cells take them as they are; a cell that is new or cut in
  another way takes those of the nearest earlier fluid with the slope there, held between the values
  around it.
- **What walls push** (`volumes.rs`). A wall that moves with v pushes ρ v·A through its place. Added up
  over a step, this has to be what the cells lose in volume. Cells that open and close make a small
  difference; it is laid on the walls that move (`Sweeps::AsCells`) as long as it is below a quarter
  of what they sweep, and what goes beyond is counted: `Volumes` tells what was swept, evened out
  and lost. The fluid itself balances in every step to rounding.
- **A room without an opening** has to keep its volume: its sweeps are brought to a sum of nothing. One
  that is made smaller is refused (`NoWayOut`), as the fluid cannot be pressed together, but for what a
  closing valve traps: in a room below a hundredth of all fluid the walls push nothing, and it counts
  as lost.
- Second order backwards in time, the first step of first order, as other flows over time.
- Not with heat, flames, carried substances, several fluids, a gas that is pressed together, sectors.

`Agreement` finds the motion that suits flow and structure alike from tries: a quasi-Newton method
whose matrix is learnt by least squares from the last tries and steps.

## Between flow and bodies (`kangal-analysis`, `flow_structure/touch.rs`)

Each piece of a wall belongs to the nodes of the finite elements at its material place, with the
weights of the element there. Displacements come to the wall and forces go to the nodes by the same
weights, so sum and work are the same on both sides. The place is found by going back along the
displacement a few times.

`flow/moved.rs` moves the skin of the drawn bodies: its triangles are no longer than a cell, each
corner goes with the displacement at its place. Room, fineness and frame stay those of the drawn
parts. At an inlet or an opening the skin moves only in the plane of it, over four cells beside it.

## At rest (`flow_structure/steady.rs`)

1. The flow past the parts as drawn: this is also what the result is compared with.
2. Its push on the parts, with their other loads: a static solution (`compute_structure_on`), with
   connections and contact as there.
3. The next place of the walls by `Agreement`, no more than four cells away; new cells; the flow
   goes on from the last one. Until no place differs by more than a thousandth of the largest
   displacement or of a cell.

What was not reached is said with its size. The parts bend in proportion to the push: a surface
that turns by more than 0.15 rad, or a wall held all around whose slope would stretch it by more
than a thousandth, is pointed out. Where no fluid is, the pressure around counts as zero, the same
zero as that of the openings.

## Both over time (`flow_structure/over_time.rs`)

The parts begin undeformed in the steady flow past the stiff ones. In each step:

1. New cells once, for walls at the place the last two steps lead to. Volumes swept are taken as the
   real motion has them (`Sweeps::AsTold`), the cells stay.
2. Flow with the velocity of the walls, its push on the parts, the parts one step on
   (`kangal_fe::loaded::Marching`: stiffness, mass and damping with the weights of the flow's own
   formula in time), a better velocity by `Agreement`. Again until both agree.

Because flow and parts are solved for the same instant, the fluid that moves with a light part is no
load that comes a step late: exchanging only once a step grows without bound when the fluid is as heavy
as the part (P. Causin, J.-F. Gerbeau, F. Nobile, 2005). A step that did not agree is counted and said.

## Parts that move (`flow_structure/moving.rs`)

`Moved Part` is a load of the flow studies, `forms/moved_part.rs`: along an axis or about one, by a
table, a sine, at a steady speed, or as the flow pushes it. Between rows of a table a monotone cubic runs, at rest at both ends. The parts are
stiff, each skin is turned and shifted whole. Push, moment about the axis and power of each part are
read from the walls in every step; the course of the result holds the force on the moved parts alone.
The notes give the swept volume and what of it got lost where cells opened and closed.

What the walls sweep on the whole is read from their skins as drawn (`flow/wet_skin.rs`,
`Sweeps::AsDrawn`): the triangles before which there is fluid, each times its speed. The pieces of
the cells only say how it is spread. In the corner between a piston and its bore the cells cut the
volume differently in every step. With a bore of 10 mm in coarse cells the speed of the oil was 6 to
9 % off, up and down, and the push, which follows from how fast that speed changes, swung by more
than its own size. The time a step takes does not grow by more than a look for the nearest wall for
each triangle of the skin.

Pieces in that corner can be told as the bore's, and then lack in the push on the piston: in a duct
eight cells wide a tenth of its face in the mean, in some steps far more. Mending it means parting such
pieces by the walls they stand for. Until then the study measures what is missing against the drawn
skin (`wet_skin.rs::missing`). Above a tenth a motion that comes from the flow is refused; with a told
one the result is doubtful and the push on the part is not told in words.

The speed of a motion that is told is the slope of its curve (`speeds.rs`), not a difference of
places: twice the formula in time over a start from rest gives 0.5, 2 and 0.75 times the push in the
first steps.

## Bodies the flow moves (`flow_structure/pushed.rs`)

`Way::Pushed`: mass, moment of inertia, weight less that of the fluid whose place the body takes (the
pressure of the flow is told without the weight of the fluid), spring, damping, stops.

- **Balance.** With the weights of the flow's own formula in time, `v = new q - sum old q`, the place
  after a step follows from `(m new^2 + b new + c) q = F + W + c q0 + (m new + b) sum old q +
  m sum old v`. All forces are those at the end of the step.
- **Agreement.** The fluid that has to move along pushes back by its added mass, so taking the answer
  as the next try grows without end once that is more than the mass of the body. `Agreement` finds
  the motion instead, 20 tries at most, on cells made once a step for where the last speed leads
  (`Sweeps::AsTold`). Steps that do not agree are counted and said.
- **Stops.** The place is held between them. A body that comes with speed leaves with a part of it;
  its past is rewritten as if it had always come from the stop, for the flow as well. What holds it
  in a blow is spread over one step.
- **Free in all ways** (`Moves::Freely`): the place of the centre, and a turn told as a vector since
  the last step; the moment of the motion `L` is carried, not the speed of turning, so nothing is
  made up when the axes of inertia differ.

## Where a valve stands (`flow_structure/stands.rs`)

In a steady flow the part is looked at in five places between its stops, then between the first two
of which what is left goes from pushing it on to pushing it back (regula falsi, the side that stays
counted half). No such pair: it stands on a stop. More than one: said. It does not tell whether the
part flutters.

## Gaps that shut (`flow/shuts.rs`)

A gap narrower than a cell is open or closed by chance. Told a width, the faces that seal shut it: as
soon as the least way to what lies before them is below (the sides of a guide do not count), the walls are thicker by the width wherever both
lie within three widths, fading out in the last. It opens at one and a half times the width. What
passes is 0 to the last digit. A thin film in it is not computed.

## A wheel followed over its turn (`flow_structure/pulses.rs`)

A Moved Part at a steady speed takes its cells anew each step, so any wheel can turn past any
housing. Of its last whole turn the mean is told and `c_k = 2/N sum p_j exp(-i k Z w t_j)` for
k = 1, 2, 3; and by how much the mean changed from the turn before. A formula of second order in time
gives 0.962, 0.994, 0.998, 0.9995 of a swing with 20, 40, 60, 90 steps for each blade.

A turning part of the room whose cells slide past those that stand is not built: cut cells keep no
outline of their pieces, and without the common pieces of both sides the amounts that pass would not
be the same on both.

## Measured

| Case | Result |
|---|---|
| Piston that pushes a liquid out of a channel, 200 steps (`moving_tests.rs`) | force within 1.4 % of mass times acceleration, no volume lost |
| Piston on a spring before a column 25 times its mass | period 1.004 of the exact one, swing 0.99 of the first after 2.5 periods, 3 tries a step |
| Rod that swings across cells in a closed round basin | force 1.021 of the mass a fluid without friction adds; volume to 7e-5 of what is swept |

Written, not measured yet: the leaf behind a rod (published drag, lift and tip), a slide that closes
a channel, and all of `kangal-analysis/tests/flow_structure.rs` and `flow_moving.rs`.

## Sources

- J. Degroote, K.-J. Bathe, J. Vierendeels, Computers & Structures 87 (2009) 793: quasi-Newton with
  least squares.
- S. Turek, J. Hron, "Proposal for numerical benchmarking of fluid-structure interaction between an
  elastic object and laminar incompressible flow", 2006.
- S. Timoshenko, S. Woinowsky-Krieger, "Theory of Plates and Shells": a strip held at both sides.
- O. Reynolds' theory of thin films, any book on lubrication.

- F. N. Fritsch, J. Butland, SIAM J. Sci. Stat. Comput. 5 (1984) 300: slopes of a monotone cubic.
- P. Causin, J.-F. Gerbeau, F. Nobile, Comput. Methods Appl. Mech. Eng. 194 (2005) 4506: why the
  exchange has to be implicit for light parts.

## Not built

- Large rotations and stretching of the parts, and material that yields.
- Heat, gases that are pressed together, free surfaces with walls that bend.
- Shells and frames in a flow: only solids.
- Parts that touch each other in the flow: the gap closes when it is narrower than a cell, and
  nothing pushes back, but for a Moved Part with a gap that shuts and with stops.
