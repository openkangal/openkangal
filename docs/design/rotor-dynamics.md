# Rotor dynamics

Crate `crates/kangal-rotor`: a shaft of beams with rigid discs on bearings, seen
from outside. Door: `crates/kangal-analysis/src/structure/rotor.rs` makes the beams
and discs from solids.

## Interface

`Rotor { stations, shaft, discs, bearings, housing }`; any consistent units, rad/s.

| Function | Gives |
|---|---|
| `whirls(speed, count)` | frequencies, growth, sense, shapes, remainder |
| `campbell(speeds, count, orders, stopped)` | lines over the speed, critical speeds for each engine order, `stable_up_to` |
| `unbalance(speeds, unbalances, stopped)` | orbits at every station, forces of the bearings |
| `interferences(lines, blades, sources, ...)` | modes of a bladed wheel driven by vanes and engine orders |

## Method

* Beams of Timoshenko with the inertia of their sections; stiffness, mass and
  gyroscopic matrix are integrated from the exact static shapes. Shear factor
  of Cowper for hollow round sections.
* Bearings: stiffness and damping 2 x 2 with coupling, by a table over the speed,
  and a stiffness against tilting.
* The damping of the material turns with the shaft and drives the whirling above
  the critical speed; `stable_up_to` finds the border.
* The quadratic eigenvalue problem is written in the modes at rest, scaled so no
  entry is larger than the highest frequency (`whirl.rs`).
* Lines are followed by the likeness of the shapes and the nearness of the
  frequencies. Where one finds no motion at the next speed (bearings that change
  much between both) the piece is halved, up to 12 times. A critical speed is searched
  between two speeds until it is known to 1e-9 of itself.
* Sense: 1 for circles with the turning, -1 against it. Unbalance drives no pure
  circle against the turning (`Critical::is_driven_by_unbalance`).

## Which bearings

**Try bearings of other stiffness** (`Speeds::map`, `src/map.rs`) gives every bearing the same
stiffness all round, from one end of a range to the other at 61 places even by their logarithm,
and draws the critical speeds over it.

* Without damping and with even bearings the shaft runs in circles, so a critical speed is a
  root of `K u = w^2 (M - G) u` in one plane, `G` the inertias about the axis: symmetric, no speed is
  missed and nothing is followed. Only circles with the turning are in it, which unbalance drives.
* A disc thinner than it is wide has `diametral - polar < 0`: it takes a motion away, so there may be
  fewer lines than motions followed.
* **Critical speeds this far off** (`apart`) is held against the running speed or the whole range
  it runs through (`running_to`). The user says the distance: rules differ. In the table a critical
  speed is far enough, near but low (its peak `1 / (2 ratio)` no more than **Peaks that may be near**),
  too near, or not driven. `RotorValues::judged`; nothing of it is in the stamp, so changing the
  wish computes nothing again.
* `RotorValues::clear` reads from the map which stiffnesses keep every line out of the shut band.
  That is without damping and with equal bearings: a hint for the choice, then compute with the real ones.

## Uneven bearings

`Restraint::ShaftBearing { uneven }`: other values down than across, and what a way in one direction
gives as force in the other, eight numbers as tables of oil films have them. Down is an axis of the
part; `x` of the rotor is the way down of the first such bearing and `y` a quarter turn on, the way
the shaft turns. Others are turned into that frame. Down within 30 degrees of the shaft is refused.
Not together with other values at a speed. Such a rotor runs in ellipses; coupled stiffness of unlike
sign can make it whirl by itself, `stable_up_to` finds where. In a blow the coupled stiffness is left
out, and said.

## On its housing

`Rotor::housing` (`src/housing.rs`) is what the bearings stand on when it moves too: symmetric tables of stiffness,
damping and mass over its own unknowns, and for each bearing how its seat goes with them, two ways and two slopes.
With `r` the unknowns of the shaft and `h` those of the housing a bearing sees `d = N r - H h`, so its table `B` stands in
`[N -H]' B [N -H]`; the housing's unknowns stand behind both planes. It stands still, so it has no gyroscopic part, and
it need not be round.

* **Bearings stand on** in a Rotor Dynamics or Unbalance Response study takes a [condensed part](condensed-parts.md)
  that is held at its feet. It is another body of the same analysis and is left out of the rotor. A bearing goes to the
  nearest kept place, at most a twentieth of the length of the rotor away; the way between both is counted as stiff.
* Whirls, critical speeds, unbalance and running up go with it. The frequencies are those of both together; the
  pictures show the rotor. The growth of its motions has the damping of the condensed part in it.
* Refused: the map over the stiffness of the bearings, and a shaken base, which would have to say how it takes the
  housing along. A shaft that twists does not feel its housing.
* Tried in the window with a shaft on two arms, soft across and stiff along: it bounces at the two speeds of the
  stiffnesses in series (`kangal-commands/tests/analysis/session_rotor_housing_tests.rs`).

## Running up

`Rotor::run_up` (`src/run_up/`) follows the rotor while its speed changes, is hit or stands on a base
that shakes (F. M. Lewis, *Vibration During Acceleration Through a Critical Speed*, 1932).

* A mass `U` off the axis at the angle `f(t)` pulls with `U f'^2` outwards and `U f''` against the turning;
  between two points of the table the speed is straight, so `f` is known exactly.
* The motion is followed in the lowest modes at rest with the turning, the damping and the bearings at
  the speed of the moment in them, by the mean acceleration of each step (Newmark), stable for every
  step. 64 steps in a turn at the highest speed or in the lowest own swing, whichever is shorter,
  and 40 in a half wave of a blow; more than 4 million steps are refused.
  That shifts frequencies by up to 0.08 %. Where a housing swings against the shaft, so that a place
  hardly moves, the little way left there can be 10 % off; the forces of the bearings are not.
* It starts swinging as it would if the first speed were held, at rest from zero.
* With a shaken base the ways are those against the base.
* The torque that speeds the shaft up is taken as large enough: a drive that sticks at a critical
  speed because the swinging takes its power is not in it.

## From solids

`structure::rotor_of(structure, meshes, plan)`: bodies named as wheels become
rigid discs with the mass and inertias of their solid; every other body is
shaft. The shaft is cut three times in each piece and becomes round hollow
beams with the same area and second moment. Flat faces across the axis are
stations, so no piece reaches over a shoulder; where a section still changes
much inside a piece (a steep cone) the area is kept and with it the mass. The sections of a
mesh are a little smaller than round ones, so the beams of a body are widened
to the volume of its solid. A wheel in one piece with its shaft
counts as a very thick beam: its mass and inertia are right, but the beam is
stiffer there than the solid.

A shaft that is not round has two ways to bend that turn with it: see
[uneven-shaft.md](uneven-shaft.md). Here it counts with the mean of both.

## Verified

`crates/kangal-rotor/tests/rotor.rs`:

* The rotor of Nelson and McVaugh (1976, 18 pieces, one disc, two bearings):
  23 published whirl speeds where it whirls 1, 2, 4 and 1/2 times a turn. The
  first five within 0.3 %, the sixth within 0.7 %. The paper rounds lengths to
  0.1 mm and the inertia of the disc to two digits, which explains up to 0.8 %
  and 1.5 %.
* A light shaft with a disc: critical speed 4e-8, orbits under unbalance below,
  at and above it 3e-7, forces of the bearings 8e-7.
* Damped bearings: place of the peak 4e-6, height 5e-4 of `1 / (2 ratio)`.
* Running up (`tests/run_up.rs`): one mass through its critical speed against the same equation in steps a
  hundred times finer, a slow way against the standing swing, a blow and a jolt against closed forms.
* The map (`tests/map.rs`): a stiff shaft bounces at `sqrt(2 k / m)` and tilts by its inertias, a very
  stiff bearing gives the pinned beam, and every place agrees with `campbell`.
* Damping in the shaft: not stable above the critical speed, with a damper to
  the ground above `1 + ratio` times it.

* A housing (`tests/housing.rs`): a stiff shaft of 0.05 t on 20 000 N/mm over a housing of 0.2 t on 50 000 N/mm swings
  at 66.28255 and 120.84844 Hz, alone at 100.65842 Hz; it tilts as on the ground. Under an unbalance shaft and
  housing go as two masses on springs, also when followed over the time.

## Not built

* Several housings, and one that turns; seals (as bearings with coupling they work
  already); discs that bend: use the wheel by sectors
  ([loaded-states.md](loaded-states.md)).
