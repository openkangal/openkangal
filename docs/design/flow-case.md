# Flow through a Part, Flow around a Part

Two study kinds on the engine of [flow-core.md](flow-core.md):
`StudyKind::FlowThrough(ThroughFlow)` for the hollow of the bodies (or a body
that is the fluid itself) and `StudyKind::FlowAround(StreamAround)` for a
stream around them. Two kinds and not one with a switch, because they differ in
what they need: openings here, a speed and a direction there. Their common
settings are `Flowing`: fluid, temperature, pressure, heat, cells, rounds.

## What it stands on

`Basis::Own`: the engine makes its cells from the solids, so a flow needs no mesh
of the analysis, and its stamp holds no settings of one (`stamp_of_own`). It needs
no material of the part either, unless heat runs through the solid
(`StudyKind::reads_material`).

| Load | Says |
|---|---|
| Inlet | speed, volume or mass that enters, and how warm |
| Opening | the pressure over that around |
| Wall | turns about the axis of a round face, slides, is rough, or is the plane the flow is mirrored at (`slips`) |
| the loads of heat | a wall that is warm, gives heat, or loses it |

A flat face stands for its holes, the wall of a passage for its one end in a
flat face (`kangal_analysis::flow::passage`). A wall without a load is still and
smooth and lets no heat through.

A stream goes along an axis turned by two angles (`StreamAround::way`): up, away from
`down`, and then to its left. Drag is what the force has along it, lift what it has square
to it, up. Bodies drawn as one half stand before a mirror (`StreamAround::mirror`): the room
ends at that side of them and nothing passes there. Whatever would tell the halves apart is
refused: a stream, a floor or a fall across the mirror. The numbers of drag and lift are
those of the whole, forces those of the half, and a remark says so. The temperatures of a heat case can be taken as
a feed: they stand on the walls.

## What comes out

`FlowValues`: flow and mean pressures at every end, loss, forces and what of them
is friction, drag and lift number, the fastest place, heat, Reynolds number, and
how far the numbers can be trusted, with the remarks of the engine. The verdict
is the first row of Results and the first note of the report.

Two things lie beside the values on the skin in the file of results
([kresults.md](../format/kresults.md)): the state of the walls (`WallState`),
which heat and statics take, and an even grid of the room (`RoomGrid`) for the
pictures. The grid is coarser than the cells: numbers never come from it.

Faces that no fluid touches have the temperature of the metal at them where heat runs
through the bodies, else that of the nearest wall of the same body. The row of the walls'
temperatures names the bodies its two ends are on, so that a wall that only closes the room
does not pass for the part.

## Pictures

| Shown | Where |
|---|---|
| speed | on a plane that cuts the room; walls are drawn plain |
| pressure, temperature | on the walls; with a cut also in the fluid |
| friction, heat flux, film | on the walls |

Speeds need a plane: without one the room is cut across its shortest side, where
the most fluid is, and a stream through the middle of the bodies. Arrows stand on
the same plane. Lines of the flow start at places spread evenly over the fluid
and are followed both ways on the grid.

The points of the grid do not end where the walls do. A point nearer to a wall than a
ten-thousandth of a step is on it, whichever side rounding put it, and on the wall is not in
the fluid (`depth` 0). Between points (`RoomGrid::at`) only those in the fluid count, so a
speed is carried on up to the wall instead of running to zero over a whole step, which looked
like slow water nobody had computed; the plane is cut where the depth is 0. Nothing carried
on is stored: a point outside keeps a speed of 0 and a depth that is not positive. As this is
done where the grid is read, older files look right as well, but for flecks at the edges of a
flange, which have a wrong depth there.

## What it warns of

* a turbulent flow with more than two ends: the loss at sharp branches does not
  yet settle with finer cells (flow-core.md, "Measured");
* a gas faster than 100 m/s whose density is taken as even;
* a flow that does not come to rest, balances that are off, walls whose first
  cells are too far or too near for the wall law;
* fewer than eight cells across the narrowest opening or the body: fit for comparing at most,
  and fewer than four doubtful. A flow in coarse cells comes to rest just as well as one in
  fine ones, so the rounds say nothing of it.

The Reynolds number of a stream is that of the narrower width of what it sees of the bodies
(`flow/shadow.rs`): the diameter of a ball and of a rod across it, not the root of the area,
which made a rod ten diameters long three times as thick.

## Checked against

* `kangal-analysis/tests/flow_case.rs`: oil through a bore with heat, a cube in a
  stream;
* `kangal-commands/tests/analysis/session_flow_tests.rs`: the same from the window.
  The loss of a short bore lies between that of the finished profile
  (Hagen-Poiseuille) and twice it;
* the engine itself: the flow problems of `kangal-verify`.

## Zones

A Flow Zone (`Load::Zone`) takes a body out of the walls: it only marks a part of
the room, through `Shape::Body` of the engine, which asks how deep a place lies in
it. Cells at its skin count by the part of them inside.

| Zone | Does |
|---|---|
| filter or packing | takes a v + b v² of pressure for each metre, the way data sheets give it; the same in all directions. v is that at the place: at a wall the fluid sticks inside the filter too, in a layer of √(viscosity / a), so in a passage not much wider than that it takes more than for the mean speed |
| fan | raises the pressure evenly over its thickness along an axis |
| around a rotor | is looked at from a frame that turns about the axis of its round face; walls that lie whole inside turn with it, unless a Wall with zeros says otherwise |
| heater | makes heat evenly |
| bed of grains | takes what S. Ergun (1952) says for grains of a size and an empty part |
| plate with holes | takes `z = ((√((1 - s) / 2) + 1 - s) / s)²` times the dynamic pressure before it, `s` the open part: sharp holes in a thin plate, narrowing and widening. The loss is spread over the thickness of the body and acts along the way through alone; how far a plate straightens a slanting flow is not known |
| honeycomb | takes the loss of a filter along its passages and so many times that across |
| fan by its curve | adds `P(Q)`, a parabola from the pressure without flow to the flow without pressure (`kangal_flow::FanCurve`); `Q` is the mean flow through the zone. What it adds less as more passes holds the velocity, so the point is found within the rounds of the flow. Other turns `n`: `n²` times the pressure, `n` times the flow. Beyond its ends the last slope goes on |

The curve holds for the density it was measured at; it is not turned to another one.

### Positions of a wheel

`FlowZone::Rotor::positions` (`flow/positions.rs`): the steady flow is computed once for each, the
bodies that lie whole in the zone turned by `2 pi / blades * k / positions` with all their faces, so
openings and conditions keep their numbers. A body of which only some faces lie inside cannot be
turned and is refused. Mean and range of the rise of total pressure, of the moment and of the push
square to the axis go into the notes; picture and numbers stay those as drawn. Forces on what turns
come from `FlowOutcome::wheels`, which every flow with such a zone has. Only a flow by itself does
this: with heat in the bodies and in a sensitivity more than one position is refused.

## Bladed discs

Bladed Disc (`forms/bladed_disc.rs`, `kangal_flow::BladedDisc`, `blades/`) stands for a wheel of
slender blades that are not drawn. Its body is a zone; middle and thickness along the axis come from
it, hub and tip from the first and the last row of the table.

- **Load.** At each cell of the disc the velocity along the axis and around it gives the angle of the
  flow, chord and angle of the blade the lift and drag of its section
  (`cl = a (angle - a0)`, held at the largest lift; `cd = c0 + c2 angle^2`). `Z c / (2 pi r)` of the
  ring is blade. The push is smeared evenly over the thickness and the turn; the shares of the cells
  are scaled so that together they are the whole disc.
- **Tips.** `F = 2/pi acos(exp(-Z (R - r) / (2 r |sin phi|)))` (Prandtl, Glauert) on the load, since
  the cells already hold the speed the disc makes.
- **Thrust held.** All blades are turned by one angle, by the line through the last two thrusts,
  every 50 rounds; the rounds do not end before it is within 0.1 %.
- **Rings.** `by_rings` solves the same blade ring by ring without cells; the notes of a flow around
  a part put both side by side. Known: 46.3565 N and 2.74304 N m for the propeller of
  `blades_tests.rs`; ideal discs in the same file.

Not in it: a stream that enters at a slant beyond what the angles tell, stall over time, the wake of
single blades, tables of measured sections by Reynolds number, sections, gases that are pressed
together, sensitivities.

## Ends

* **Stir** (`Load::Inlet::stir`): `k = 1.5 (I u)²`, eddies of 0.07 of the bore. Not typed: 5 % and
  ten times the own viscosity, as ever.
* **Swirl**: about the middle of each opening, everywhere as steep.
* **Mean pressure** (`Load::OpenEnd::even`): over the opening the pressure keeps 95 % of what the flow
  brings; the rest holds the level. What an eddy draws back in comes from rest.
* **Grille**: `z` times the dynamic pressure on top of that of the surroundings.
* **Height above the sea** fills in the temperature and the pressure of the standard atmosphere
  (ISO 2533, to 20 km); it is not kept itself.

A gas that is pressed together refuses these, and so does the sensitivity of a grille, of a mean
pressure and of a fan by its curve.

## A wall that blows

Blowing Wall (`forms/blowing.rs`, `Does::Blows`) stands for a porous wall or many small
holes: the faces become openings through which a mass or a mean speed enters evenly,
with a temperature and a share of the substance or fuel. It is a described load of the
flows, which have code of their own (`LOOSE` in `forms/mod.rs`). What it cannot tell:
single jets, their higher speed, and whether they come off the wall. Such faces have no
friction and hand no heat to other studies.

## How the rounds go

`Flowing::ends` and `begins` (rows in `flow_rows/rounds.rs`, `flow::Runs` below them):

- **End.** As before the forces and the loss stand still; or they are *known* to 1, 0.3 or
  0.1 %, and the remarks tell each with its doubt; or all balances. Between two pressures the
  amount that passes is followed as well.
- **Begin.** From rest; from the same flow in cells four times and twice as large
  (`flow/begins.rs`), all sizes scaled alike, so the three values also give the limit for ever
  smaller cells and what the last is off; a set with fewer than four cells across the narrowest
  place is left out. From the last result of the study, or from another flow (input `begun`):
  both are read off the points of the room that are stored anyway, so the turbulence begins
  anew and the first rounds are not those of one long run.
- **Shorter steps** for what blows up (flow-core.md, "Rounds that go wrong").
- **Which equations** tell of the turbulence, and what others would say:
  [flow-turbulence.md](flow-turbulence.md) (rows in `flow_rows/eddies.rs`).
- **Without friction** (`Swirls::Frictionless`): all walls slip and a millionth of the viscosity
  is left. No heat, no gas that is pressed together, no moving walls.

Coarse cells first do not cure a loss that does not converge, as that of a sharp branch
(flow-core.md, "Turbulent flow in real parts"): they show it.

Not built: velocity and pressure in one system, which has to be timed against these rounds
first; going on bit for bit from a file; heat alone on a flow that is kept.

## Over time, carried, grains

* **Cells** may follow the flow ([flow-following.md](flow-following.md)); it may be computed on a
  flat or a round section, and gaps may be closed ([flow-sections.md](flow-sections.md)).
* **Over time** ([flow-over-time.md](flow-over-time.md)): even steps or steps by their error,
  from the steady flow or from rest. Every step gives the
  force; some moments keep their pictures. Mean, swing and beat are read from the
  later half, or from a time that is typed; drag and lift are then of the mean force.
* **A substance** is carried without acting back. It spreads by itself and with the
  eddies (their viscosity over 0.7). At the ends stand its mean and its unevenness,
  the spread over the mean: how well two streams have mixed.
* **Grains** start where fluid enters, each for the same part of it, or evenly before
  the bodies of a stream, and act back on nothing unless that is asked for
  ([flow-sprays.md](flow-sprays.md)). Drag (Schiller and Naumann) and their weight
  move them.

## Grains that feel eddies

The engine is `crates/kangal-flow/src/read/tracks/`, the study's side `kangal_analysis::flow::grains`
and the rows `flow_grain_rows.rs`. A new study follows the eddies; one saved before they were followed
opens without them. Rows say what all walls do, the load Wall for Grains (`forms/grain_wall.rs`) what
some do instead. A mirror plane throws grains back as their mirror images would come over; the ground
under a stream is a wall for them. Of grains that differ in size, results tell in groups of the same
mass how many of each stayed and left.

* **Eddies** (`eddies.rs`): the flow around a grain is the mean one and a swing with the deviation
  `σ = √(2k/3)` that remembers itself for `0.15 k/ε` (Gosman and Ioannides 1983; others have up to 0.30, so `Eddies::remembered` takes
  another number and a catch should be told for both), less for a grain that
  falls through the eddies, and across its fall less than along it (Csanady 1963). Swings alone would gather fine dust where the flow is calm;
  Thomson's drift (1987), `σ ∂σ/∂x`, keeps an even share even. Heavy grains get the part
  of it by which they follow (Bocksell and Loth 2006). Swings are the same in all directions, also beside
  a wall, where in truth those square to it are the smaller ones: fine dust is caught too often there.
* **Sizes** (`sizes.rs`): Rosin and Rammler 1933, cut off at both ends. Each grain followed stands for the
  same mass.
* **Walls** (`strike.rs`): a grain stays, keeps typed parts of its speed square to the wall and along it,
  or those of quartz on aluminium by the angle (Grant and Tabakoff 1975, as later papers repeat its numbers). One too slow to leave
  the wall slides along it without friction, and stays where it stops.
* **Chance** belongs to the number of the grain and the seed, never to a thread: the same digits on every
  machine.

Known answers: `eddies.rs`, `sizes.rs`, `flight_tests.rs` (an even share stays even, height after a bounce,
settling speed, share above a size).

## Gas that is pressed together

`Flowing::fast` hands the same case to the solver of [flow-gas.md](flow-gas.md)
(`kangal_analysis::flow::fast`): openings become reservoirs or outlets at their absolute
pressure, inlets a mass flow, a stream its state on all sides. Its flow is told again
in the terms of a case, so results, pictures and the values at the walls are the same,
with the speed over that of sound beside them. Own values make an ideal gas whose
density at the temperature and pressure of the study is the one typed. Refused by
name: zones, time, a substance, heat in the bodies, rising by warmth, and an inlet
that draws out.

## A fuel that burns

`Flowing::burns` (`kinds/flow_fire.rs`) lets methane, propane, hydrogen or kerosene
vapour burn in air that flows through a part; the method is in
[burning.md](burning.md). The share of each Inlet is then the stream of fuel. A mass
that enters is of the gas as it enters there, not of air. `kangal_analysis::flow::fire`
refuses by name what does not go with it: gas that is pressed together, time, a
further substance, heat in the bodies, and a case into which no fuel comes. Results
and report add the heat of burning, unburnt fuel, carbon monoxide and oxygen in the
dry gas, the hottest gas and how uneven the temperature is that leaves; pictures add
the stream of fuel and the fuel not burnt yet. The heat into the walls goes to a
Steady Heat study like that of any other flow.

## Into a static case

A Static study takes the push of a flow as a feed (`flow_push`), through the same wire
as temperatures: on each piece of the skin the flow touched, the pressure over that
around into the solid and the friction along it, as forces at the middle of the piece
(`engines/pushes.rs`). So the sum is that of the flow whatever the two meshes are. A
body that is the fluid itself has no walls and gives none. A result a study of flow
kept without its walls is refused by name. The case can take a push of particles
beside it, but how its result changes with the shape is refused then.

## Not built

* A feed takes the end of a flow over time, not one of its moments.
* A rotor is computed in one position, not over a turn.
* Ends that share the flow by given parts, the profile of a long duct at an inlet, values of an end by a
  table over place or time, an end that lets waves of a gas out, two ends that belong together.
* A loss by measured points, a zone with grains of a temperature of their own, the core of an exchanger, the
  twist a fan gives, a piece that repeats along the stream, sources of mass, the age of the air.
* Free surfaces (the Free Surface study has them, in cells: [flow-two-fluids.md](flow-two-fluids.md);
  the Splashing study by particles). Bodies that
  bend in the flow have a study of their own, those that move as told are the load Moved
  Part ([flow-structure.md](flow-structure.md)).
