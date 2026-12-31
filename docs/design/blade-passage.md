# Blade Passage

The flow through a wheel of equal blades, computed in one of its passages: fans, pump
wheels, propellers in a pipe, stirrers in a round vessel, rows of vanes; or through
several rows one behind the other. It gives the rise of the pressure, the power and the
efficiency over the flow.

| Part | Where |
|---|---|
| What it asks for and gives | `kangal-model/src/analysis/forms/passage.rs` |
| Window, words, help, sentences | `kangal-cmd-analysis/src/forms/passage/` |
| From solids to numbers | `kangal-analysis/src/flow/ring/` |
| Cells in a part of a ring, sides that turn into each other | `kangal_flow::Room::Around`, `Mesh::sector` ([flow-core.md](flow-core.md)) |

## What is drawn, what is found

The wheel is drawn whole, its axis is X, Y or Z through the origin. Bodies marked with
Still Body are its housing, which must be round about the axis; all others turn.
`outline.rs` asks where the material is and finds the rest:

* the radius and the ends of the wheel, its bore, the hub at both ends;
* for a wheel the fluid leaves outwards the height of its back at the rim, where a
  still wall goes on;
* the side of the housing the fluid is on. What lies beyond the housing counts as
  material, so that no fluid passes outside of it.

Every place is turned into the first passage before the walls are asked (`walls.rs`).
So the two sides of the passage meet although the skins are made of triangles, whose
number around the axis is a multiple of the blades. Hub and pipe go on straight before
and behind the wheel, by lengths over its radius.

Without a housing a wheel along the axis stands in a round pipe, a gap wider than its
blades; with no gap it has a ring. Outwards a housing is needed that reaches beyond the
rim: there the pressure is taken.

## How it is computed

Steady, in a frame that turns with the wheel; velocities are kept as seen from outside.
The flow enters evenly with the swirl typed, and leaves at an even pressure. The speed
of the tip decides whether it swirls (above 50 000 by radius); then the two equations
of `flow-core.md` are used. Several flows run from the largest to the smallest, each
from the one before.

* Rise: total pressure behind less that in front, each the mean over what passes.
* Power: the torque of pressure and friction on all that turns in the passage, times
  the speed. Efficiency: flow times rise over it; for a wheel that takes power from the
  fluid the other way round.
* Power found again: the swirl carried out less that carried in, over the torque of all
  walls. It is one but for errors of the cells and tells how far to trust the rest.

**A gas that is pressed together** (`ring/pressed.rs`) comes from a total pressure and
temperature and leaves against a pressure, so the points of the curve are pressures
behind the wheel, from the least on. It is air, or burnt gas of a fuel with at least the
air it needs, with its heat capacity over the temperature ([flow-gas.md](flow-gas.md)).
Efficiency is the work without losses between the two total pressures over the work of the
wheel; power found again is the warmth behind, less what walls gave. Told beside: mass
flow, ratio of the total pressures, rise of the total temperature, heat of the walls.

Pictures show all passages, with speeds as seen from the wheel.

## Rows one behind the other

Each Blade Row is a body, or several, with its own number of blades and its speed over
that of the study; bodies no one names are the row of the study itself, and Still Bodies
go round all rows. The rows are sorted along the way of the fluid and the room is cut
halfway in each gap (`ring/rows.rs`).

The rows are computed in turns (`ring/march.rs`). A row hands on its means over the turn at
15 heights: total pressure, total temperature and the direction, and takes back the static
pressure the next row has in front (`ring/spread.rs`). Half of each change is taken. The
rows agree when neither what passes nor a pressure differs by more than 0.2 %; a point that
does not get there is marked. The speed along the way that is handed on is what passes over the
whole area, wakes and all, and not its mean by what passes: behind blades with wakes that mean
is larger, and scaled back to the flow it took as large a part of the swirl away. Beside its levels
a row therefore hands on the radius times the speed around of all that passes it. In a liquid the
next row gets just that moment with just that flow; a gas takes the direction instead. Behind the
last row the pressure rises outwards as its swirl
needs it.

All rows together give rise or ratio, power and efficiency; a table tells each row. With
several speeds, the slowest first, flows go down with the speed and a rise of the pressure
with its square. For a gas the points make the table **Map of the machine** in the order and
the units a compressor or a turbine of the Flow Network study takes: 1/min, kg/s, ratio above 1,
efficiency from 0 to 1.

**The moments are balanced** (`ring/moments.rs`): what all walls of a row do to the fluid has to be
the change of its swirl through the row, and what a row gets what the one before it lets go. Where
either is off by more than 5 % of the largest moment, Results warns with the row and both numbers.
5 % is the bound at which the power of a single wheel is reported as not found again: both are read
off the same walls. Moments below 1 % of that of a flow at 45 degrees are not judged, nor the
walls of a row that blow gas in.

## Heat of the walls

With *The walls take heat* the walls of the bodies have one temperature, and the film, the
temperature it counts from and the heat are kept for every triangle of the skin
(`WallState`). A Steady Heat study takes them, and computes the flow again with its own
temperatures until both agree (`ring/turns.rs`, [heat.md](heat.md)). A Blowing Wall on faces
lays cooler gas on them, evenly over the face or out of rows of holes; a mass flow is that of
all blades.

## Rows of holes

An even film with the same mass cools better than holes do: spread out, the gas hardly pushes.
A Blowing Wall can therefore blow through a row of holes in each blade (`ring/holes.rs`), told by
number, diameter, angle to the wall, and the places of the first and the last in percent of the
faces. The wall stays a wall. What a hole brings goes into the cells over its mouth, an ellipse
for a slanted hole (`kangal-flow/src/gas/jets.rs`): its mass, its push along its own direction and
its energy. The shares of the cells add up to one, so the sums are exact whatever the cells are;
cells above a third of the diameter smear the jet, and Results says so.

The holes are told their mass, or the total pressure behind them: then each passes what a nozzle
without losses would against the pressure it meets, times a part that is typed, so holes near the
nose blow less. Told of each row: the blowing ratio M = ρc Vc / (ρ V), the momentum ratio
I = ρc Vc² / (ρ V²) and the width of a slot of the same area, π d² / (4 p); ρ V is that of the gas
two diameters above the wall. Below I = 0.4 the jets lie on the wall, up to 0.8 they lift and
come back, above they are gone (D. G. Bogard, handbook of gas turbines, 4.2.2.1). Jets bring
turbulence as they find it. Not done: formulas for the film of round or fan-shaped holes, whose
constants stand in no open source we could read.

## What a builder reads

`ring/builder.rs` parts the flow before and behind each row into 15 equal shares, from the inside
to the outside, and tells of each its radius, total pressure and temperature by the mass, the
angle of the mean speeds, radius times speed around, the speed behind over that before as seen
from the row, and the loss of the row: the total pressure missing, seen from the row and with the
gain of a changing radius taken in, over the total less the plain pressure before. The rooms
before and behind count with it. At 10, 50 and 90 % of the height the pressure round the blades is
drawn over the way along the axis: in a gas as the speed over that of sound the pressure stands
for, else over the push of the flow before the row. Power number P/(ρ n³ d⁵) and flow number
Q/(n d³) are told of a liquid. The diffusion factor needs the chord and is told by Bladed Wheel.

## Limits

* Only means go from row to row: no wakes, no swirls of the flow, nothing that swings.
* A row the fluid leaves outwards is the last one; no vanes around it, no scroll, no way
  from the outside inwards.
* Nothing comes in unevenly in front of the first row.
* Friction on the outer sides of discs and in seals is not in the power.
* Ratio and efficiency count what comes in front, not what walls blow in.
* Single jets are seen only where holes are told; slow flows know the even wall alone.
* No grid that follows the blades, no slots or seals that open into the passage; the gap over
  the blades gets 2 to 16 cells across.
* Burnt gas does not burn on or fall apart, and rubs and conducts as air.
* No vapour: whether a pump cavitates is not told.
* A wheel far from its flow stalls and never comes to rest; such points are marked.

## Checked against

Tests in `kangal-analysis/tests/ring_case.rs`: long straight blades that make the fluid turn as
the wheel does, whose power is known by hand; either way of turning; a housing in the place of
the pipe; slow air by both solvers; warm air whose loss is what the walls take; air out of the
hub. Two rows: rows that reach into each other are refused (`rows_case.rs`), and a row in other cells
gets the flow and the moment that wakes carry (`ring/spread.rs`). Two tests of whole stages are
switched off: that the vanes behind a wheel take its moment back, which came out at 0.060 of
0.083 N m before the swirl was handed on as above and has not been computed again since, and that a
gas gets as much warmer as the power says, where the rows do not come to agree.
The solver in a part of a ring is held against the whole ring
(`kangal-flow/src/solve_sector_tests.rs`).

There is no comparison with a measured wheel. A candidate is the low-pressure fan of the
European Acoustics Association (S. Schoder, F. Czwielong, arXiv 2211.12014): 495 mm, nine
blades, 1486 1/min, 1.4 m³/s, 126.5 Pa and 53 % measured. The angle its blades stand at is
only in the published geometry.
