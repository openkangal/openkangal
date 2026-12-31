# Flow of gases with shocks

`kangal_flow::gas` computes gases whose density follows their pressure: nozzles, valves,
vents, bodies in a fast stream, shocks, friction heat. It uses the cells, the
turbulence and the gradients of `flow-core.md`, but not its pressure equation: there
the density is one number.

## Use

`GasCase` holds the gas (`Gas`: gas constant, heat capacity, viscosity by
Sutherland's law, Prandtl number) and a `GasCondition` for each place:

| Condition | For |
|---|---|
| `Total` | gas from a reservoir: total pressure and temperature, direction; what presses harder goes back into it |
| `TotalBy` | the same, by the place: what another row of blades hands on |
| `MassFlow` | a known rate, kg/s |
| `Blows` | a wall that blows square to itself through many small holes, kg/(s m²); it may turn |
| `Pressure`, `PressureBy` | where it leaves, evenly or by the place; not felt where it leaves faster than sound |
| `Quiet` | over time: where it leaves and waves shall not come back |
| `Stream` | a free stream round a body |
| `Wall` | at rest, sliding, turning, without friction; insulated, of a temperature, with a flux or an exchange behind it |

Pressures and temperatures are absolute. `solve_gas` gives a `GasFlow`: density,
pressure, temperature and velocity in the cells, `WallValue` at walls, and at each
opening mass flow, total pressure and temperature. Mass, and energy with the work of
walls that move, are balanced in the result. `gas::hand` has the formulas to check a
result with: choked mass flow, area and speed, shocks.

## Heat capacity over the temperature

A gas has one heat capacity, or a curve (`Gas::warms`, `gas/warmth.rs`): two polynomials
that meet at a temperature, as mixtures of `kangal-burn` give them
(`Gas::of_mixture`). Energy, speed of sound and the change without losses then follow the
curve. It is meant for gas that has burnt and does not change any more: nothing falls
apart or burns on. It rubs and conducts as air. Problem `nozzle-burnt` holds it against the
flow along one line.

## Gas under pressure

`Gas::dense` holds a cubic law (`kangal_burn::Cubic`, Peng and Robinson 1976) from the critical
temperature and pressure and the acentric factor. `gas/dense.rs` is the one place that knows of
it: density, energy, speed of sound, changes without losses and the state at rest all come from
there, by pressure and temperature. The thin gas keeps its short formulas.

- The heat capacity given is that of the thin gas; the law adds its part.
- Walls and ends see waves by the exponent of the density the pressure follows, `density x sound^2
  / pressure`, in place of the ratio of the heat capacities. Gas from a reservoir is looked for
  among all states the reservoir can send, so that energy and entropy are kept to the digit.
- The gas root is taken always. Where the denser root holds less free energy the gas would
  condense: the result says where, and nothing is computed of it.
- What it conducts and its viscosity stay those typed.
- For carbon dioxide a law of 42 terms (Span and Wagner 1996) tells how far the short one is off
  where the gas is farthest from a thin one: 2.4 % at 300 K and 50 bar. It is not used in the
  cells, being some hundred times slower.

`nozzle-dense`: 14 % more passes a throat from 100 bar and 400 K than a thin gas would let
through.

## Over time

`march_gas` (`gas/marching.rs`): steps all alike, 20 rounds each at most, until a thousandth is
left of what was off at the start of the step. A step that does not settle is halved, four times
at most; if it blows up even then the place is named, and if it only creeps on it is taken and
told. The result tells how many cells sound crosses in a step.

`Quiet` ends let waves out. Of the two waves at an end one runs out, `p + d c u`, taken from the
cells; the one that runs in, `p - d c u`, changes only by `K (p - p_outside)` each second, `K =
part (1 - M^2) c / size` (Poinsot and Lele 1992). With the state at the start of the step
remembered that is one line for the pressure, and a very long step gives the pressure outside. No
source at hand confirms the usual part of 0.25; the result says so. A stream round a body has no
such ends: its sides meet the stream far away.

Not built: turning into liquid, steps by their error, ends that enter quietly.

## How it computes

| Part | Choice | Why |
|---|---|---|
| Unknowns | mass, momentum and energy together | a shock is where all three jump |
| Faces | SLAU2: one flow of mass, one pressure (Kitamura and Shima 2013) | no constant to choose; still sharp where the gas is slow |
| Within a cell | slopes of velocity, pressure and temperature, limited after Venkatakrishnan | second order; no new peaks at a shock |
| Rounds | implicit, sweeps to and fro without a matrix (after Yoon and Jameson 1988) | little memory; cells in groups of 8192, so any number of threads gives the same digits |
| Boundary | its state follows from the cells alone, first from the neighbours, then with the slopes | with a boundary that is a round behind, the limits of the slopes went round in circles beside a shock |
| Walls | only the sum of their areas in a cell counts as something waves pass | walls on two sides hold each other; counted one by one they slowed thin cells tenfold |
| Pressure on a wall | what the cell carries there, changed by the wave without loss that brings the gas to the velocity of the wall | with the carried pressure alone, sound that struck walls cut out of cells was thrown back a little stronger: waves across a bore or round a ball never died, slow or fast, and no round came to rest |
| Walls in a round | hold the momentum square to them, each cell by a matrix of its own | in thin cells that wave is far stiffer than what passes through; along the walls nothing is held |
| Last rounds | the mixture of the last eight that would have changed least (Anderson 1965) | slow waves die out sooner |
| In time | second order backwards, rounds within each step | |
| Turbulence | the two equations of `flow-core.md` with density and viscosity by cell; wall law with recovery temperature | |
| Turning region | velocities stay those seen from outside; faces move with the region | a gas at rest stays at rest, work of the walls appears in the energy |

Pressure forces are summed as they stand. A cell closes to rounding, so that an even
pressure pushes on nothing.

## Part of a ring

`Room::Around` makes the cells of one passage of a wheel: in rows around the axis,
cut at the walls as elsewhere, with walls of the whole wheel (`Repeated` turns one
blade into all). Both ends then match cell for cell. Faces between them turn
vectors by the pitch (`Mesh::sector`). Corners that hang in the side of a larger cell
lie in its flat triangles, so that bent cells close as well. `Mesh::join_sector` does
the same for blocks. Liquids run in it as well (`solve`), with one zone that turns
everywhere.
