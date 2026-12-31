# Flow Network

A liquid or a gas in a network of pipes, valves, tanks, heat exchangers and
machines on shafts: settled, slowly changing, or over time. One study serves a
cooling circuit, a ventilation duct, a hydraulic line, a turbocharger and an
engine; the running line of an engine, its start and the thrust on its bearing
are results of the network, not studies of their own.

* Solver: `crates/kangal-network` (SI units, no document, no window).
* Maps of drawn or sized wheels: `crates/kangal-turbo/src/offdesign`
  ([machine-maps.md](machine-maps.md)).
* Description: `crates/kangal-model/src/analysis/forms/network.rs`.
* Window: `crates/kangal-cmd-analysis/src/forms/network/`.

## In the window

The study is described like others ([study-kinds](../patterns/study-kinds.md)),
on the basis `Numbers`: it needs neither a solid nor a material. Each component
is a load of it. Components stand between *points*, which are numbers the user
chooses; those with the same number meet. Shafts and controllers have numbers
too, 0 stands for none.

| Component | What it is |
|---|---|
| Open End | pressure and temperature held from outside |
| Pipe, Bend or Fitting | friction, fittings, height, heat through the wall |
| Valve | Kv, opening, check valve, relief valve |
| Hole or Nozzle | with the push of its jet |
| Seal | labyrinth, straight or stepped, or a plain gap |
| Tank | full, with a cushion of gas, or open |
| Flow Source | a flow whatever the pressure |
| Heater or Burner | a power, or fuel with its mass |
| Heat Exchanger | two streams, also of different fluids |
| Pump or Fan | one point or a curve |
| Compressor, Turbine | a typed map, one point, or a Bladed Wheel of the document |
| Shaft, Motor or Brake | inertia, friction, torque by speed |
| Controller | temperature, pressure, flow, speed or kelvins above boiling |
| Room beside a Disc, Face under Pressure | axial thrust |
| Other Fluid | of a circuit that is not full of the study's fluid |
| Metal Part | a mass with one temperature: wall, rotor, housing |
| Heat Path | from a metal part to a stream, another one, a point or the surroundings |
| Turning Holes | cooling holes and channels in something that turns |
| Flow through a Wheel | momentum and pressure of the flow in the axial thrust |
| Compressor by Volume, Steam Turbine | plants whose fluid boils: [network-boiling-oil.md](network-boiling-oil.md) |
| Cylinder, Four-Way Valve, Oil Pump or Motor, Flow Control Valve | oil hydraulics: the same note |

What changes over time, the curve of a pump and the map of a machine are typed
or pasted tables (`RowsForm`; `Item::rows`). Pressures are total pressures
against vacuum.

## Equations

Each point has a pressure and a temperature, each component a mass flow. With a
fluid that boils a point has its heat content instead of the temperature.

* Mass: what flows into a point leaves it or is stored there.
* Energy: written against the enthalpy of the point itself, so that only what
  flows in counts; an unbalanced mass on the way to the solution does not look
  like heat. A liquid carries p/ρ with it, so throttling warms it.
* Component: flow and pressures fit; a passage has the inertia L/A of its
  fluid.
* Shaft: J dω/dt is the sum of the torques; a held one says what it needs.
* Metal part: m c(T) dT/dt is what its heat paths bring and what is made in
  it. A stream takes up heat along its way: with G the conductance and C the
  heat a kelvin of the flow carries, C (1 - exp(-G/C)) (T_wall - T).
* Mixture: each gas mixed into a circuit has its share of the mass as one more
  unknown at every point, carried by the flow and stored in tanks.
* Controller: proportional with reset, output 0 to 1. At its limits the kept
  part is held back.

| Part | Taken from |
|---|---|
| Friction | Churchill 1977, one formula from laminar to rough |
| Slow flow through fittings | Hooper 1981, with one constant for all |
| Gas in a pipe | the total pressure by the Mach number to second order; within 2 % of the flow of Fanno up to 95 % of choking |
| Hole, valve | Bernoulli; for a gas the ideal nozzle, choked at its critical ratio |
| Labyrinth | Martin 1908, Stodola 1927; carry-over after Hodkinson 1939 |
| Heat exchanger | effectiveness by transfer units (Kays and London), across each other also with one stream mixed and for a shell with tubes there and back; each film grows with its flow to a power, `1/UA = 1/G1 + R + 1/G2` |
| Pump by one point | parabola with 4/3 of the head at no flow, as EPANET |
| Maps | corrected speed and flow; between the lines as similar flows |
| Flow through a compressor | a column of gas moved by the pressures (Greitzer 1976) |
| Room beside a disc | a turning core between two layers, set to the closed room of Daily and Nece 1960 |
| What it stirs from edge to edge | the flow in the layer of a free disc, von Kármán 1921: six times the moment over ω a², less what flows through |
| Heat capacity of gases | the polynomials of `kangal-burn`, from 298.15 K; air and burnt gas have one source |
| Heat conductivity of gases | of air as measured, after Sutherland; of others Eucken 1913 |
| Film in a channel | Gnielinski 1976; even flow 3.66, in a slit 7.54 |
| Film on a disc | from the drag on it, by the likeness of heat and momentum |
| Growth of a disc by turning | Timoshenko and Goodier, section 32 |

## Gases that are mixed

A circuit of air can take in water vapour (relative humidity of an Open End)
and what a fuel leaves (a Heater or Burner with a fuel by name, a Flow Source).
Heat capacity, gas constant and viscosity then follow the mixture at each point.
A flame burns completely to carbon dioxide, water and nitrogen as long as there
is air; what finds none goes on without giving heat, and this is told. Nothing
falls apart, so above some 1900 K the temperatures are a little too high; the
result says so. Maps of machines are read by the speed of sound of what enters.

A fuel by its heating value alone warms the gas and leaves it as it is.

## Metal, clearances and thrust

A metal part has one temperature. This is enough while heat goes through it
more easily than into it (Biot number below 0.1); else it is made of several
with heat paths between them. In the settled state it is as warm as its paths
make it.

The clearance of a labyrinth can follow the running state: rotor and housing
grow by expansion times radius times how much warmer than when it was measured
they are, the rotor also with the square of its speed. When the two would touch
the clearance is what wear leaves, and this is told.

Turning holes press the fluid outwards by the solid turning of what is in them
and take its swirl from the shaft. How much of the hole flows follows from the
rounding of its edge, its length and the Reynolds number.

Pressures of the network are total ones, except at the edge of the room beside a
disc: there it is that at the wall. Holes that begin or end at such a point know
it. They take from the room how fast its gas turns at that edge, and see the
pressure at the wall with that of the motion against them: gas that turns with
the holes brings none, gas at rest all of ρ (ω r)² / 2. The swirl typed for the
holes does not count there. Where several rooms meet, their swirls count by what
each brings.

The axial thrust of a shaft is the sum of the rooms beside its discs, its faces
under pressure and, for each flow into or out of a wheel, the static pressure
and the momentum along the axis. All pressures count against the surroundings.

## A running schedule

Start, idle, full, slowing down and stop are one table over time: the speed or
temperature a Controller is to keep, a fuel over time, or a shaft that is held
at a course. The network finds the rest. No second kind of table is needed.

## Into other studies

A load can take a line of the solved network in place of its value
(`Input::what` = `course`, `kangal-model/src/analysis/course_feeds.rs`). It is
chosen in the dialog of the load, since only there it is clear which shaft or
point goes where; a wire on the map says so.

| Load | takes |
|---|---|
| Rotation | the speed of a shaft |
| Pressure | the pressure of a point, less that around the network |
| Temperature Change | point or metal part, less the temperature free of stress |
| Fixed Temperature, Convection, Radiation | point or metal part |
| Turning Surface | speed of a shaft or flow of a component, temperature, whole pressure |
| Cooled Wall | the temperature of the hot gas |
| Turning Side of a Running Gap study | the speed of a shaft |
| tables of Creep Life and Weld Fatigue | temperatures; or speeds and pressures as how many times the loads act |

A heat load in Heat over Time and the turning side of a Running Gap study follow
the whole course. In a load with a running schedule the course takes the place of
one column; the others stay as typed, with a row wherever either has one
(`course_rows.rs`). Other studies have the
value at one moment, the last one or a chosen one; two static cases at two
moments make the two ends of a cycle of a Fatigue study. Into a table of loads a
speed goes with its square, since the stresses of turning do, against the speed
at which the loads act in full. A settled network gives its one state.

The values come in when a study is computed: the document keeps what was typed,
the stamp has the network in it, and a changed network puts the study out of
date. A line whose name is gone is refused by name.

Pressures are total pressures. On a wall along which the fluid runs fast the
static pressure is lower.

## How it is solved

All equations at once, by Newton's method with differences for the
derivatives; each unknown's step is cut by itself (pressure ½ to 2 times,
temperature 0.7 to 1.4 times).

*Settled*: from standstill by a time made up for it that runs faster and faster
(pseudo-transient continuation, Kelley and Keyes 1998). What comes to rest that
way is a state the network can keep. Tanks keep the state they start with.

*Slowly*: a settled state at every moment, each from the last one. Moments
without one are left out and told.

*Over time*: the implicit two-step formula of second order for steps of any
length, on what is stored. Every jump or bend of a table begins anew with a
short step. The error is the distance to where the last steps led. A source that
jumps sets the columns in the pipes going by a knock, a pressure without end for
no time: the flows after it come from the balance of the joints, shared by the
inertia of the pipes (`solve/jump.rs`), and no step has to follow it.
Once all is at rest the warmth of a joint counts only as far as something flows
through it, else the rounding of the flows would hold up the steps: ten minutes
after a stop of an engine take a few seconds.

*Waves*: only when asked for. Half of each piece of a pipe's fluid then belongs
to either end and gives under pressure. Good for the first height of a water
hammer; short waves run slightly too slowly.

## Compared with

`crates/kangal-network/src/tests` (water, air, oil, machines, metal, mixed gases)
compare the solver with known
results; `crates/kangal-verify/src/problems/network` holds four reference problems.

### Running lines of small engines

`tests/engine/measured.rs`. An engine of 97 N on a university's test bench
(*Applied Sciences* 14, 2024, 6754), and four of another maker (*Processes* 13,
2025, 3200, from the maker's curves). None comes with dimensions: the wheels are
sized for the largest point, so only what follows at less speed is a finding.

**What was measured.** Of the first engine speed, thrust, temperature and
pressure before the turbine (its table 3). Its air and fuel (tables 9 and 11)
are computed there from these, with a turbine of 0.84 at every speed. They do
not go together: by the article's own values the jet would need an opening 21 %
smaller at 68 295 turns than at the largest point, and the nozzle does not move
(test `the_air_of_the_article_needs_another_nozzle`). So only the measured
values are compared, at the same speed.

| Turns a minute | Before turbine, bar, measured / found | °C | Thrust, N |
|---|---|---|---|
| 115 675 | 2.27 / 2.25 | 690 / 690 | 88.9 / 87.3 |
| 105 423 | 2.00 / 1.96 | 630 / 618 | 67.8 / 65.3 |
| 88 787 | 1.66 / 1.61 | 586 / 557 | 42.8 / 40.6 |
| 68 295 | 1.36 / 1.33 | 596 / 526 | 22.0 / 21.5 |
| 55 320 | 1.23 / 1.21 | 618 / 528 | 13.4 / 13.4 |
| 47 160 | 1.17 / 1.15 | 592 / 534 | 9.3 / 9.5 |
| 34 951 | 1.10 / 1.09 | 609 / 558 | 4.6 / 5.1 |

Pressures are found within 4 %, thrust within 11 %, temperatures within 8 % of
the absolute value, except at 68 295 and 55 320 turns, where the engine is 8 to
11 % hotter. Nothing proves these two temperatures wrong, and why this engine is
hotter there is not known. The other four say how much an engine may differ from
wheels that are guessed: above half of the speed the temperature behind the
turbine is off by -8, +6, 0 and -12 % in the mean of each, 13 % at the worst
point, and by -4 % in the mean of all. The thrust of the two largest is up to
25 % low.

**What the comparison depends on.**

* A turbine loses more in thin, slow gas. The mean line takes Soderberg's
  loss at the Reynolds number of each point, and a map that knows its real state
  carries it to others ([machine-maps.md](machine-maps.md)).
* A sized compressor wheel must not choke at its own point
  ([machine-maps.md](machine-maps.md)).
* The turbine and the nozzle are cut for what the map of the compressor takes, not
  for the estimate of the sizing, which would be 30 K too cold at full speed.
* The drag of bearings grows about with the speed, the power with its cube, so they
  do not take the same part of the power at every speed.

The way from the maps to the running line was repeated in a script that uses no
map and solves each state from the mean lines: at 62 % of the speed 0.124 kg/s
and 1.37 bar in both, 514 and 504 °C before the turbine (constant heat capacity
in the script). The maps lose nothing.

An engine whose rotor stands while its fuel burns is a steady state of the
network too. A search that begins with a light rotor can end there; look at the
speed first when a temperature seems far too high.

## Limits

* Gases are mixed only into air. Nothing falls apart in a flame, and vapour
  does not condense.
* A gas follows p = ρ R T: no steam that condenses, no refrigerant.
* A liquid that boils is told, not followed.
* A compressor or turbine sized from its largest point stands for no particular
  one: at part speed the temperature before the turbine may be off by some 10 %
  of the absolute value either way. Drawn wheels or a measured map say more.
* Beyond its surge line a compressor is only told to be there: the cycles of
  surge are not to be trusted.
* The films of an exchanger follow the flows by a power, not the temperatures of the
  fluids. Its metal has one temperature.
* A labyrinth does not know that its rotor turns; holes do not know what a
  stream loses that has to turn into them.
* Parts grow freely in a clearance; how they hold each other comes out of a
  Static study.
* A chart keeps the 24 lines with the largest values; only those can go into
  other studies.
* A film coefficient does not go into other studies, only the temperature.
* Mixing at a junction loses no pressure of its own; give the legs their loss
  coefficients.
* The equations are kept in a full matrix: some hundred points are quick, some
  thousand are not.
* Points are numbers in the dialogs; there is no drawn diagram yet.
* Courses in running schedules together with a Running Gap study and turning
  surfaces have tests of their rows only.
